//! Every default shortcut against the written shortcut specs (Jason,
//! 2026-12-22: "a test that checks all the keyboard shortcuts and makes
//! sure they are wired properly and firing correctly").
//!
//! `SPEC` is the expected list, written from the behaviour specs, not from
//! the code: Default shortcuts v1.1 (SC-xxx), the missing-keys spec of
//! 2026-12-02 (KD-xx) and the maintainer's later rulings (named in the
//! row). Later rulings replace SC rows: KD-Q1 (Shift+R is Key Scale in
//! Items mode and Quick Align elsewhere, Jason 2026-12-22), UIC-18
//! (Ctrl+Tab and Ctrl+Shift+Tab page the tool tabs, owner-approved 2026-11-25), UIC-206 (` hides and shows
//! the palettes), SW-01 (Shift+W is the Edge Weight tool, measured
//! 2026-12-22), SC-117 in Polygons mode (P makes no polygon there,
//! measured 2026-12-22, tool-recheck P-KEY-MAKE-POLYGON), SC-096 (Ctrl+E is
//! DForm, which took Bend's place, Jason 2026-12-31). Each row presses its key in the app's real key dispatch
//! (`key_event_commands`, what a key press runs) with the pointer over the
//! 3D view, in each selection mode it names, and checks that exactly the
//! named command runs (or nothing, for "-").
//!
//! `DIFFERS` holds the rows where the app does something else today. They
//! are waiting for the maintainer's ruling; the test checks the app still
//! does what that list says, so a change in either direction shows up.
//! `NO_SPEC` lists factory shortcuts no spec covers. A new factory
//! shortcut must go in `SPEC` or `NO_SPEC`, so nothing goes unlisted.
//!
//! Keys that take another path are covered elsewhere: pies, Space (Mini
//! Properties) and K (Tool Properties) open from the keyboard code before
//! this dispatch; Cmd+N/O/S (files) go through `input::file_shortcut`; and
//! the Mac menu bar is what scripts/real-keys.py presses for real.
use crate::input_devices::input;
use crate::input_devices::key_dispatch::KeyPress;
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// `id | chord | modes | command`. Modes: V, E, P, I (Items); a trailing
/// `t` means with the Move tool active. "Cmd" is the spec's Ctrl (Cmd on a
/// Mac, Control elsewhere, spec v1.1); "Ctrl" is the real Control key.
/// Sorted by id.
pub(super) const SPEC: &[&str] = &[
    "KD-Q1 | Shift+R | I | Key Scale",
    "KD-Q1 | Shift+R | VEP | Quick Align",
    "PF-10 | Shift+Tab | VEPI | Toggle Subdivision",
    "PF-10 | Tab | VEPI | Toggle Catmull-Clark",
    "SC-001 | F1 | VEPI | What's This?",
    "SC-012 | Cmd+Z | VEPI | Undo",
    "SC-013 | Cmd+Shift+Z | VEPI | Redo",
    "SC-014 | Cmd+C | VEP | Copy Selection",
    "SC-014 | Cmd+V | VEP | Paste Selection",
    "SC-014 | Cmd+X | VEP | Cut Selection",
    "SC-015 | Ctrl+R | VEPI | Repeat Last Edit",
    "SC-016 | Alt+R | VEPI | Repeat Last Command",
    "SC-021 | 1 | VEPI | Vertices",
    "SC-022 | 2 | VEPI | Edges",
    "SC-023 | 3 | VEPI | Polygons",
    "SC-024 | 4 | VEPI | Materials",
    "SC-025 | 5 | VEPI | Items",
    "SC-026 | 6 | VEPI | Pivot",
    "SC-027 | 7 | VEPI | Center",
    "SC-029 | Shift+Space | VEPI | Toggle Item Mode",
    "SC-030 | Ctrl+Shift+Space | VEPI | Select Next Mode",
    "SC-031 | Alt+1 | VEP | Convert to Vertices",
    "SC-031 | Alt+2 | VEP | Convert to Edges",
    "SC-031 | Alt+3 | VEP | Convert to Polygons",
    "SC-040 | Period | VEP | Zoom In",
    "SC-042 | Comma | VEP | Zoom Out",
    "SC-044 | Slash | VEP | Turn",
    "SC-045 | Shift+Slash | VEP | Turn Upright",
    "SC-046 | Shift+Slash | I | Turn",
    "SC-047 | A | VEPI | Frame All",
    "SC-048 | Shift+A | VEPI | Frame Selection",
    "SC-049 | F | I | Items: Frame Selection",
    "SC-050 | Cmd+A | VEPI | Align Selected",
    "SC-051 | Cmd+Shift+A | VEPI | Fit and Align Selected",
    "SC-053 | Alt+0 | VEPI | Maximise Viewport (Alternate)",
    "SC-053 | Numpad0 | VEPI | Maximise Viewport",
    "SC-054 | NumpadDecimal | VEPI | Perspective View",
    "SC-055 | Numpad1 | VEPI | Top View",
    "SC-057 | Numpad2 | VEPI | Front View",
    "SC-059 | Numpad3 | VEPI | Right View",
    "SC-061 | Numpad4 | VEPI | Shaded View",
    "SC-062 | Numpad5 | VEPI | Texture View",
    "SC-063 | Numpad6 | VEPI | Matcap View",
    "SC-064 | Numpad7 | VEPI | Wireframe View",
    "SC-065 | Numpad8 | VEPI | Solid View",
    "SC-066 | Numpad9 | VEPI | Vertex Map View",
    "SC-069 | NumpadDivide | VEPI | Wireframe Overlay None",
    "SC-070 | Shift+NumpadDivide | VEPI | Wireframe Overlay Uniform",
    "SC-071 | Cmd+NumpadDivide | VEPI | Wireframe Overlay Colored",
    "SC-073 | NumpadMultiply | VEPI | Toggle Work Plane Display",
    "SC-074 | O | VEPI | Viewport Properties",
    "SC-078 | Q | VEPIt | Drop",
    "SC-080 | Escape | VEPI | Drop Selection",
    "SC-080 | Escape | VEPIt | Drop",
    "SC-083 | Ctrl+D | VEPIt | Reset Tool Attributes",
    "SC-084 | Equals | VEPI | Larger Handles",
    "SC-084 | Minus | VEPI | Smaller Handles",
    "SC-085 | 0 | VEPI | Toggle Handle Style",
    "SC-086 | Ctrl+0 | VEPI | Toggle Handles",
    "SC-088 | W | VEPI | Move",
    "SC-089 | E | VEPI | Rotate",
    "SC-090 | R | VEPI | Scale",
    "SC-092 | Y | VEPI | Transform",
    "SC-093 | Alt+Shift+E | VEPI | Axis Rotate",
    "SC-094 | T | VEP | Element Move",
    "SC-095 | Ctrl+T | VEPI | Soft Drag",
    "SC-096 | Ctrl+E | VEPI | DForm",
    "SC-097 | Shift+Y | VEP | Flex",
    "SC-097 | Shift+Y | I | Key Transforms",
    "SC-098 | Shift+S | VEP | Smooth",
    "SC-099 | Shift+X | P | Extrude",
    "SC-099 | Shift+X | E | Edge Extrude",
    "SC-099 | Shift+X | V | Vertex Extrude",
    "SC-100 | Shift+L | VEPI | Radial Sweep",
    "SC-101 | Shift+Q | E | Grow Quads",
    "SC-102 | Z | E | Extend",
    "SC-103 | Shift+V | VEPI | Mirror",
    "SC-104 | B | P | Bevel",
    "SC-104 | B | E | Edge Bevel",
    "SC-104 | B | V | Vertex Bevel",
    "SC-105 | Shift+B | VEPI | Polygon Bevel",
    "SC-106 | Alt+B | VEPI | Sketch Extrude",
    "SC-108 | G | VEPI | Edge Slice",
    "SC-109 | Shift+C | VEPI | Polygon Slice",
    "SC-110 | Alt+C | VEPI | Loop Slice",
    "SC-111 | S | E | Slide",
    "SC-111 | S | V | Vertex Slide",
    "SC-112 | D | E | Edge Subdivide",
    "SC-112 | D | VP | SDS Subdivide",
    "SC-113 | Shift+D | VEP | Subdivide Options",
    "SC-114 | F | P | Flip",
    "SC-116 | Ctrl+L | V | Split",
    "SC-117 | P | VE | Make",
    "SC-117 | P | P | -",
    "SC-118 | Shift+T | VEPI | Triple",
    "SC-119 | V | E | Edge Spin",
    "SC-120 | Alt+V | P | Spin Quad",
    "SC-121 | Shift+O | VEP | Make Open Curve",
    "SC-122 | Ctrl+P | VEP | Make Closed Curve",
    "SC-123 | Shift+W | VEP | Edge Weight",
    "SC-125 | M | VEPI | Set Material",
    "SC-126 | Backspace | VEP | delete",
    "SC-127 | Shift+Backspace | P | Remove",
    "SC-127 | Shift+Backspace | E | Edge Remove",
    "SC-127 | Shift+Backspace | V | Vertex Remove",
    "SC-128 | Ctrl+Backspace | P | Polygon Collapse",
    "SC-128 | Ctrl+Backspace | E | Edge Collapse",
    "SC-128 | Ctrl+Backspace | V | Vertex Collapse",
    "SC-129 | Delete | VEP | delete",
    "SC-136 | Alt+W | VEPI | Action Center Origin",
    "SC-137 | Alt+E | VEPI | Action Center Pivot",
    "SC-138 | Alt+A | VEPI | Action Center Automatic",
    "SC-139 | Alt+S | VEPI | Action Center Selection",
    "SC-140 | Alt+D | VEPI | Action Center Selection Center Auto Axis",
    "SC-141 | Alt+F | VEPI | Action Center Screen",
    "SC-142 | Alt+Z | VEPI | Action Center Element",
    "SC-143 | Alt+X | VEPI | Action Center Local",
    "SC-144 | Alt+G | VEPI | Action Center Pivot Center Parent Axis",
    "SC-146 | Alt+Shift+A | VEP | Select All",
    "SC-147 | ArrowUp | VEP | Select More",
    "SC-148 | ArrowDown | VEP | Select Less",
    "SC-149 | Shift+ArrowDown | VEP | Shrink",
    "SC-149 | Shift+ArrowUp | VEP | Grow",
    "SC-150 | ArrowLeft | VEP | Previous Loop",
    "SC-150 | ArrowRight | VEP | Next Loop",
    "SC-151 | Shift+ArrowLeft | EP | Add Previous Loop",
    "SC-151 | Shift+ArrowRight | EP | Add Next Loop",
    "SC-153 | L | VEP | Loop",
    "SC-154 | Alt+L | VEP | Ring",
    "SC-155 | CloseBracket | VEP | Connected",
    "SC-156 | OpenBracket | VEP | Invert",
    "SC-157 | Shift+OpenBracket | VEP | Invert",
    "SC-158 | Shift+CloseBracket | VEPI | Close Loop",
    "SC-159 | Shift+G | VEP | Select Between",
    "SC-161 | Semicolon | VEPI | Select Through",
    "SC-161 | Semicolon | VEPIt | Select Through",
    "SC-163 | H | VEPI | Hide Selected",
    "SC-164 | Shift+H | VEPI | Hide Unselected",
    "SC-165 | Ctrl+H | VEPI | Hide Invert",
    "SC-166 | U | VEPI | Unhide",
    "SC-168 | J | VEPI | Lock Selected",
    "SC-169 | Shift+J | VEPI | Lock Unselected",
    "SC-170 | Cmd+J | VEPI | Lock Invert",
    "SC-171 | I | VEPI | Unlock",
    "SC-172 | Home | VEPI | Align Work Plane to Geometry",
    "SC-173 | Shift+Home | VEPI | Align Work Plane to Selection",
    "SC-174 | Ctrl+Home | VEPI | Align Work Plane to View",
    "SC-175 | End | VEPI | Reset Work Plane",
    "SC-177 | PageDown | VEPI | Walk Work Plane In",
    "SC-177 | PageUp | VEPI | Walk Work Plane Out",
    "SC-178 | Shift+PageDown | VEPI | Rotate Work Plane Z",
    "SC-178 | Shift+PageUp | VEPI | Rotate Work Plane X",
    "SC-179 | Alt+O | VEPI | Offset Work Plane to Surface",
    "SC-180 | X | VEPI | Snapping Toggle",
    "SC-181 | F11 | VEPI | Snapping Options",
    "SC-182 | Ctrl+Shift+T | VEPI | Element Snap",
    "SC-200 | F6 | VEPI | Preset Browser Popover",
    "SC-201 | F7 | VEPI | Graph Editor",
    "SC-203 | F8 | VEPI | Preview",
    "SC-205 | N | VEPI | New Mesh",
    "SC-206 | L | I | Add Locator",
    "SC-208 | Ctrl+D | I | Items: Duplicate Hierarchy",
    "SC-209 | Ctrl+Alt+D | I | Items: Duplicate",
    "SC-210 | Shift+D | I | Instance",
    "SC-216 | Ctrl+G | VEPI | Parent to Group Locator",
    "SC-223 | Ctrl+P | I | Parent",
    "SC-223 | P | I | Parent in Place",
    "SC-224 | Ctrl+Shift+P | I | Unparent",
    "SC-224 | Shift+P | I | Unparent in Place",
    "SC-241 | Shift+ArrowDown | I | Last Frame",
    "SC-241 | Shift+ArrowUp | I | First Frame",
    "SC-242 | Shift+ArrowLeft | I | Back One Frame",
    "SC-242 | Shift+ArrowRight | I | Forward One Frame",
    "SC-243 | Comma | I | Step Back",
    "SC-243 | Period | I | Step Forward",
    "SC-244 | Ctrl+ArrowDown | I | Last Key",
    "SC-244 | Ctrl+ArrowUp | I | First Key",
    "SC-245 | Ctrl+ArrowLeft | I | Previous Key",
    "SC-245 | Ctrl+ArrowRight | I | Next Key",
    "SC-246 | Slash | I | Play/Stop",
    "SC-247 | S | I | Key Selected Channels",
    "SC-248 | Shift+E | I | Key Rotation",
    "SC-248 | Shift+W | I | Key Position",
    "SC-249 | Shift+S | I | Key Selected Items",
    "SC-250 | Shift+Z | I | Select Animated Items",
    "SC-250 | Z | I | Select Item Channels",
    "SC-258 | F9 | VEPI | Render",
    "SC-263 | Alt+Shift+F9 | VEPI | Open Render Window",
    "SC-AUDIT-3 | Shift+F5 | VEPI | operandi.python.runScript",
    "SC-AUDIT-4 | Alt+Enter | VEPI | Go to Command Line",
    "SC-AUDIT-4 | Alt+NumpadMinus | VEPI | Catmull-Clark Level Down",
    "SC-AUDIT-4 | Alt+NumpadPlus | VEPI | Catmull-Clark Level Up",
    "SC-AUDIT-4 | Cmd+Alt+2 | VEP | Boundary Edges",
    "SC-AUDIT-4 | Cmd+F | VEPI | Find",
    "SC-AUDIT-4 | Cmd+F9 | VEPI | Render Visible",
    "SC-AUDIT-4 | Cmd+I | VEPI | Load Image",
    "SC-AUDIT-4 | Cmd+Numpad0 | VEPI | Lux View",
    "SC-AUDIT-4 | Cmd+Numpad1 | VEPI | Ray-Traced View",
    "SC-AUDIT-4 | Ctrl+Shift+End | VEPI | Last Panel Tab",
    "SC-AUDIT-4 | Ctrl+Shift+Home | VEPI | First Panel Tab",
    "SC-AUDIT-4 | Ctrl+Shift+PageDown | VEPI | Previous Panel Tab",
    "SC-AUDIT-4 | Ctrl+Shift+PageUp | VEPI | Next Panel Tab",
    "SC-AUDIT-4 | F2 | VEPI | operandi.panel.popover panel:modelingTools",
    "SC-AUDIT-4 | F3 | VEPI | operandi.panel.popover panel:brushTools",
    "SC-AUDIT-4 | F4 | VEPI | operandi.panel.popover panel:setupTools",
    "SC-AUDIT-4 | F5 | VEPI | operandi.panel.show kind:{Command History}",
    "SC-AUDIT-4 | NumpadEquals | VEPI | Toggle Smooth Shade",
    "SC-AUDIT-4 | NumpadMinus | VEPI | Subdivision Level Down",
    "SC-AUDIT-4 | NumpadPlus | VEPI | Subdivision Level Up",
    "SC-AUDIT-4 | Quote | VEPI | Swap Active and Background",
    "SC-AUDIT-4 | Shift+Alt+D | I | Instance Without Children",
    "SC-AUDIT-4 | Shift+Comma | VEP | Zoom Out More",
    "SC-AUDIT-4 | Shift+End | VEPI | Work Plane Settings",
    "SC-AUDIT-4 | Shift+F9 | VEPI | Render Selected",
    "SC-AUDIT-4 | Shift+N | VEPI | Add Item",
    "SC-AUDIT-4 | Shift+Numpad1 | VEPI | Bottom View",
    "SC-AUDIT-4 | Shift+Numpad2 | VEPI | Back View",
    "SC-AUDIT-4 | Shift+Numpad3 | VEPI | Left View",
    "SC-AUDIT-4 | Shift+Period | VEP | Zoom In More",
    "SC-AUDIT-4 | Shift+U | VEPI | Unhide",
    "UIC-18 | Ctrl+Shift+Tab | VEPI | Previous Tool Tab",
    "UIC-18 | Ctrl+Tab | VEPI | Next Tool Tab",
    "UIC-206 | ` | VEPI | Toggle Palettes",
    // The two pop-up buttons' clicks (the maintainer, 2026-12-28).
    "UIC-25 | Cmd+Numpad7 | VEPI | Toggle Transparency",
    "UIC-25 | Cmd+Numpad8 | VEPI | Toggle Analysis Views",
];

/// Spec rows the app answers differently today, `id | chord | modes |
/// what the app runs | what the spec says`, for the maintainer to rule on.
/// The test checks the app still runs that, so a fix (or a new change)
/// shows up here first. Sorted by id.
const DIFFERS: &[&str] = &[];

/// Spec rows whose key opens something before the dispatch this file
/// presses (pies, the Mini Properties, Tool Properties), `id | chord |
/// action`: checked as factory bindings only. Sorted by id.
const OTHER_PATH: &[&str] = &[
    // Jason 2026-12-22: the Layouts pie moves from Ctrl+`.
    "SC-019 | Ctrl+Alt+` | operandi.pie.open pie.layouts",
    "SC-079 | Space | Mini Properties",
    "SC-081 | K | Tool Properties",
    "SC-145 | Alt+Q | operandi.pie.open pie.selection",
    "SC-184 | Ctrl+1 | operandi.pie.open pie.toggles",
    "SC-185 | Ctrl+2 | operandi.pie.open pie.shading",
    "SC-186 | Ctrl+3 | operandi.pie.open pie.panels",
    "SC-187 | Ctrl+4 | operandi.pie.open pie.topology",
    "SC-188 | Ctrl+5 | operandi.pie.open pie.topologyPen",
    "SC-189 | Ctrl+6 | operandi.pie.open pie.inactive",
    "SC-190 | Ctrl+Space | operandi.pie.open pie.view",
    "SC-191 | Alt+Space | operandi.pie.open pie.windows",
    "SC-192 | Alt+` | operandi.pie.open pie.palettes",
    "SC-193 | Shift+` | operandi.pie.open pie.toolPalettes",
    "SC-194 | Ctrl+Shift+` | operandi.pie.open pie.viewportRestore",
    "SC-195 | B | operandi.pie.open pie.brushes",
];

/// Factory shortcuts no shortcut spec names, `action | note`. Sorted by
/// action.
const NO_SPEC: &[&str] = &[
    "Bridge | Jason's pick 2026-12-18 (Greg's ask)",
    "Drop Cube | Esc with the Cube tool",
    "Image Viewer: Compare Tab | render window only",
    "Image Viewer: Fit Image | render window only",
    "Image Viewer: History Strip | render window only",
    "Image Viewer: Image Processing Tab | render window only",
    "Image Viewer: Pause/Resume | render window only (SC-264 says P pauses)",
    "Image Viewer: Save Image | render window only",
    "Image Viewer: Statistics Tab | render window only",
    "Next Tool Set | Windows and Linux only",
    "Node View | no spec",
    "Preferences | no spec (the Mac's usual Cmd+,)",
    "Previous Tool Set | Windows and Linux only",
    "Show Dynamic Toolbox | our own hold (Jason, 2027-01-02)",
    "Suspend Tool | our own hold (Jason, 2027-01-02)",
    "Toggle UV Tear Off | UV view only",
    "UI Build Mode | no spec",
];

struct Row<'a> {
    line: &'a str,
    chord: &'a str,
    modes: Vec<Mode>,
    tool: bool,
    expect: Vec<&'a str>,
}

fn row(line: &str) -> Row<'_> {
    let parts: Vec<&str> = line.split(" | ").collect();
    assert_eq!(parts.len(), 4, "{line}");
    let tool = parts[2].ends_with('t');
    let modes = parts[2]
        .trim_end_matches('t')
        .chars()
        .map(|c| match c {
            'V' => Mode::Vertex,
            'E' => Mode::Edge,
            'P' => Mode::Polygon,
            'I' => Mode::Item,
            other => panic!("{line}: mode {other}"),
        })
        .collect();
    let expect = if parts[3] == "-" {
        vec![]
    } else {
        parts[3].split(" + ").collect()
    };
    Row {
        line,
        chord: parts[1],
        modes,
        tool,
        expect,
    }
}

/// A press of `chord` as the window reports it: digits and the keypad
/// twins carry where they came from.
fn press(chord: &str) -> KeyPress {
    let (modifiers, key) = input::chord(chord).unwrap_or_else(|| panic!("bad chord {chord}"));
    let keypad = chord.contains("Numpad");
    let digit = input::physical_digit(key).is_some();
    KeyPress {
        key,
        modifiers,
        digit,
        location: digit.then_some(keypad),
    }
}

/// What `chord` runs in `mode` (with Move active when `tool`), with the
/// pointer over the 3D view.
fn runs(chord: &str, mode: Mode, tool: bool) -> Vec<String> {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(mode));
    if tool {
        a.activate(Tool::Move);
    }
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    let at = a.viewport_rect.center();
    let _ = draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    let scope = a.key_scope(&ctx);
    a.key_event_commands(&scope, press(chord))
}

/// `check` on every row, the rows shared out over a few threads (each press
/// starts its own app; one after another they took over a minute). The
/// answers come back in the rows' order.
pub(super) fn on_each_row<T: Send>(rows: &[&str], check: impl Fn(&str) -> Vec<T> + Sync) -> Vec<T> {
    const THREADS: usize = 4;
    let check = &check;
    let mut answers: Vec<(usize, Vec<T>)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|first| {
                scope.spawn(move || {
                    let rows = rows.iter().enumerate().skip(first).step_by(THREADS);
                    rows.map(|(i, line)| (i, check(line))).collect::<Vec<_>>()
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    answers.sort_by_key(|(i, _)| *i);
    answers.into_iter().flat_map(|(_, a)| a).collect()
}

/// Every row, in every mode it names: the problems, one line each.
fn problems(rows: &[&str]) -> Vec<String> {
    on_each_row(rows, |line| {
        let mut out = vec![];
        let r = row(line);
        for &mode in &r.modes {
            let got = runs(r.chord, mode, r.tool);
            if got != r.expect {
                out.push(format!("{} in {mode:?}: runs {got:?}", r.line));
            }
        }
        out
    })
}

#[test]
fn every_specified_shortcut_runs_exactly_its_command() {
    let problems = problems(SPEC);
    assert!(
        problems.is_empty(),
        "{} problem(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// Center and Pivot modes take the Items-mode keys (seen by hand for F, L,
/// P and S, 2026-12-22): every Items row runs the same there.
#[test]
fn center_and_pivot_modes_use_the_items_keys() {
    let wrong = on_each_row(SPEC, |line| {
        let mut wrong = vec![];
        let r = row(line);
        if !r.modes.contains(&Mode::Item) {
            return wrong;
        }
        for mode in [Mode::Center, Mode::Pivot] {
            let got = runs(r.chord, mode, r.tool);
            if got != r.expect {
                wrong.push(format!("{} in {mode:?}: runs {got:?}", r.line));
            }
        }
        wrong
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_locator_and_a_fit_work_in_pivot_mode() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Pivot));
    let items = a.editor.scene.items.len();
    a.execute("Add Locator");
    assert_eq!(a.editor.scene.items.len(), items + 1, "{}", a.status);
    a.run(Command::Mode(Mode::Pivot));
    a.execute("Items: Frame Selection");
    assert!(!a.status.contains("Switch to"), "{}", a.status);
}

#[test]
fn the_lists_stay_sorted() {
    for list in [SPEC, DIFFERS, OTHER_PATH, NO_SPEC] {
        let keys: Vec<&str> = list
            .iter()
            .map(|l| l.split(" | ").next().unwrap())
            .collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
    }
}

#[test]
fn the_differences_still_run_what_they_say() {
    let rows: Vec<String> = DIFFERS
        .iter()
        .map(|l| l.rsplit_once(" | ").unwrap().0.to_string())
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let problems = problems(&rows);
    assert!(
        problems.is_empty(),
        "{} change(s):\n{}",
        problems.len(),
        problems.join("\n")
    );
}

#[test]
fn other_path_keys_are_bound_as_specified() {
    let factory = input::default_bindings();
    for line in OTHER_PATH {
        let parts: Vec<&str> = line.split(" | ").collect();
        let bound = factory.get(parts[2]).map(String::as_str).unwrap_or("");
        assert!(same_key(bound, parts[1]), "{line}: bound to {bound:?}");
    }
}

/// Whether two chords are the same key press on this platform ("Cmd" is
/// Control off the Mac).
fn same_key(a: &str, b: &str) -> bool {
    match (input::chord(a), input::chord(b)) {
        (Some((mods, key)), Some(_)) => input::matches_chord(b, key, mods),
        _ => false,
    }
}

#[test]
fn every_factory_shortcut_is_specified_or_listed() {
    let mut covered: Vec<(String, String)> = vec![];
    for line in SPEC.iter().chain(DIFFERS) {
        let parts: Vec<&str> = line.split(" | ").collect();
        for command in parts[3].split(" + ") {
            covered.push((command.to_string(), parts[1].to_string()));
        }
    }
    for line in OTHER_PATH {
        let parts: Vec<&str> = line.split(" | ").collect();
        covered.push((parts[2].to_string(), parts[1].to_string()));
    }
    let listed: Vec<&str> = NO_SPEC
        .iter()
        .map(|l| l.split(" | ").next().unwrap())
        .collect();
    let mut missing = vec![];
    for (action, chord) in input::default_bindings() {
        if chord.is_empty() || listed.contains(&action.as_str()) {
            continue;
        }
        // Delete Item and Delete Item Forward run `delete` over a view.
        let shown = if action.starts_with("Delete Item") {
            "delete"
        } else {
            action.as_str()
        };
        if !covered
            .iter()
            .any(|(a, c)| a == shown && same_key(c, &chord))
        {
            missing.push(format!("{action} | {chord}"));
        }
    }
    assert!(
        missing.is_empty(),
        "{} factory shortcut(s) in no list:\n{}",
        missing.len(),
        missing.join("\n")
    );
}
