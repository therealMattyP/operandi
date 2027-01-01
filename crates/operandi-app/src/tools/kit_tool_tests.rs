//! A kit's `[[tool]]` in the app: its command, Tool Properties, drags and
//! handles. The kit here is a Rust closure that leaves the mesh as it is;
//! what a real one does with the values is tested in core, in
//! operandi-python and with the app program (kit_worker/jobs_tests.rs).
use crate::drag_anywhere_tests::Rig;
use crate::handle_ids::KIT_HANDLES;
use crate::*;
use operandi_core::kit_tools::{Call, KitTools};
use operandi_core::kits::kit_contract::KitContract;
use operandi_kit_worker::api::mesh_packet::{Label, MAIN, Packet, Writer, stream};

const TOOL: &str = r#"
[[tool]]
id = "press"
label = "Panel Press"
hint = "Presses panels"
takes = "polygons"
layers = ["action_center"]
evaluate = "press"
[[tool.field]]
key = "width"
kind = "distance"
default = 0.0
haul = "left-x"
[[tool.field]]
key = "steps"
kind = "count"
default = 1
min = 1
max = 9
haul = "right-x"
[[tool.field]]
key = "depth"
kind = "distance"
default = 0.0
[[tool.field]]
key = "turn"
kind = "angle"
default = 0.0
[[tool.field]]
key = "ease"
kind = "percent"
default = 0.5
[[tool.field]]
key = "style"
kind = "choice"
choices = ["Round", "Square"]
default = 0
[[tool.field]]
key = "cap"
kind = "check"
default = true
[[tool.field]]
key = "note"
kind = "text"
default = ""
[[tool.handle]]
kind = "arrow"
field = "depth"
anchor = "selection"
axis = "y"
[[tool.handle]]
kind = "ring"
field = "turn"
anchor = "selection"
"#;

/// Answers "as it was".
fn same_mesh(call: &Call) -> Result<Box<dyn AsRef<[u8]>>> {
    let bytes = call.input.packet()?;
    let packet = Packet::read(&bytes)?;
    let mut out = Writer::new(packet.basis, 1);
    for entry in &packet.streams {
        // No maps or materials to name on the test grid.
        if matches!(
            entry.kind,
            stream::POSITIONS | stream::FACE_OFFSETS | stream::CORNER_POINTS
        ) {
            out.keep(Label::new(MAIN, entry.kind, entry.domain));
        }
    }
    Ok(Box::new(out.finish()))
}

/// Turns a kit with `TOOL` on; `kit` is each test's own, as the table of
/// tools is one for the whole program.
fn turn_on(kit: &str) -> (KitTools, String) {
    let manifest = format!(
        "[kit]\nid = \"{kit}\"\nname = \"Presses\"\nversion = \"1.0.0\"\napi_version = 4\nlicence = \"MIT\"\n{TOOL}"
    );
    let contract = KitContract::parse(&manifest).unwrap();
    let run = Box::new(same_mesh);
    let tools = KitTools::register(&contract.kit, &contract.tools, run, false);
    (tools, format!("kit.{kit}.press"))
}

fn started(kit: &str) -> (Rig, KitTools, String) {
    let (tools, name) = turn_on(kit);
    let mut rig = Rig::new(Mode::Polygon);
    rig.a.execute(&format!("tool.set {name} on"));
    let live = rig.a.editor.session.live.as_ref();
    assert!(
        live.is_some_and(|l| matches!(l.tool, Tool::Kit(_))),
        "{}",
        rig.a.status
    );
    rig.frame(vec![]);
    (rig, tools, name)
}

fn value(rig: &Rig, key: &str) -> f64 {
    rig.params().kit[key].as_f64().unwrap()
}

#[test]
fn its_command_starts_asks_and_drops() {
    let (mut rig, tools, name) = started("app_command");
    let mut say = |line: &str| {
        rig.a.execute(line);
        rig.a.status.clone()
    };
    assert_eq!(say(&format!("tool.set {name} ?")), "1");
    assert!(say(&format!("tool.set {name} maybe")).contains("on, off or ?"));
    say(&format!("tool.set {name} off"));
    assert_eq!(say(&format!("tool.set {name} ?")), "0");
    drop(tools);
    assert!(say(&format!("tool.set {name} on")).contains("No kit that is on"));
    assert!(rig.a.editor.session.live.is_none());
}

#[test]
fn tool_attr_sets_every_kind_of_value() {
    let (mut rig, _tools, name) = started("app_attr");
    for (key, typed, kept) in [
        ("width", "5cm", serde_json::json!(0.05)),
        ("steps", "3", serde_json::json!(3)),
        (
            "turn",
            "90 deg",
            serde_json::json!(std::f64::consts::FRAC_PI_2),
        ),
        ("ease", "25%", serde_json::json!(0.25)),
        ("style", "Square", serde_json::json!(1)),
        ("cap", "off", serde_json::json!(false)),
        ("note", "rim", serde_json::json!("rim")),
    ] {
        rig.a
            .execute(&format!("tool.attr {name} {key} {{{typed}}}"));
        let now = &rig.params().kit[key];
        let close = |a: &serde_json::Value| Some((a.as_f64()? - now.as_f64()?).abs() < 1e-9);
        assert!(
            *now == kept || close(&kept) == Some(true),
            "{key}: {now}, {}",
            rig.a.status
        );
    }
    rig.a.execute(&format!("tool.attr {name} steps 12"));
    assert_eq!(value(&rig, "steps"), 3., "more than its most");
    rig.a.execute("tool.attr poly.bevel inset 1");
    assert!(
        rig.a.status.contains("isn't the active tool"),
        "{}",
        rig.a.status
    );
}

#[test]
fn a_left_and_a_right_drag_set_what_the_manifest_says() {
    let (mut rig, _tools, _) = started("app_drags");
    let corner = rig.corner();
    rig.drag(corner, vec2(60., 0.));
    let wide = value(&rig, "width");
    assert!(wide > 0., "{}", rig.a.status);
    rig.drag(corner, vec2(0., 60.));
    assert_eq!(value(&rig, "width"), wide, "up and down does nothing");
    assert_eq!(value(&rig, "steps"), 1.);
    // Each drag is one step, and the tool stays.
    rig.a.run(Command::Undo);
    assert_eq!(value(&rig, "width"), 0.);
}

/// The kit gets the mesh in its own units, so the same drag on an item
/// twice the size is half the distance.
#[test]
fn a_drag_on_a_scaled_item_is_in_the_meshs_units() {
    let widths = [1., 2.].map(|scale| {
        let (_tools, name) = turn_on(&format!("app_scaled_{scale}"));
        let mut rig = Rig::new(Mode::Polygon);
        rig.a.editor.scene.active_mut().unwrap().transform.scale = DVec3::splat(scale);
        rig.a.execute(&format!("tool.set {name} on"));
        rig.frame(vec![]);
        let corner = rig.corner();
        rig.drag(corner, vec2(60., 0.));
        value(&rig, "width")
    });
    assert!((widths[0] - 2. * widths[1]).abs() < 1e-9, "{widths:?}");
}

#[test]
fn its_arrow_moves_under_the_pointer_and_its_ring_turns() {
    let (mut rig, _tools, _) = started("app_handles");
    let view = rig.a.viewport_rect;
    let handles = rig.a.handles(view);
    assert_eq!(
        handles
            .iter()
            .map(|h| (h.0, h.3.as_str()))
            .collect::<Vec<_>>(),
        [(KIT_HANDLES, "Depth"), (KIT_HANDLES + 1, "Turn")]
    );
    let tip = handles[0].2;
    assert_eq!(rig.a.handle_hit(tip, view), Some(KIT_HANDLES));
    rig.drag(tip, vec2(0., -50.));
    let depth = value(&rig, "depth");
    assert!(depth > 0., "{}", rig.a.status);
    assert!(rig.a.status.contains("Depth"), "{}", rig.a.status);
    let moved = rig.a.handles(view)[0].2;
    assert!(
        (moved - tip - vec2(0., -50.)).length() < 1.,
        "{moved:?} {tip:?}"
    );

    // A quarter of the way round, seen from the front.
    let (centre, grip) = (handles[1].1, handles[1].2);
    assert_eq!(rig.a.handle_hit(grip, view), Some(KIT_HANDLES + 1));
    let arm = grip - centre;
    rig.drag(grip, vec2(arm.y, -arm.x) - arm);
    let turn = value(&rig, "turn");
    assert!((turn - std::f64::consts::FRAC_PI_2).abs() < 0.05, "{turn}");
    assert_eq!(value(&rig, "depth"), depth);
    rig.a.run(Command::Undo);
    assert_eq!((value(&rig, "turn"), value(&rig, "depth")), (0., depth));
}

#[test]
fn every_handle_says_what_it_changes() {
    let (rig, _tools, _) = started("app_tips");
    let Some(Tool::Kit(tool)) = rig.a.editor.session.live.as_ref().map(|l| l.tool) else {
        panic!("not live");
    };
    use crate::handle_tips::HandleTip;
    let tip = |id| viewport::kit_tool_handles::tooltip(tool, KIT_HANDLES + id);
    assert_eq!(tip(0), HandleTip::new("Depth", "Drag: change Depth"));
    assert_eq!(
        tip(1),
        HandleTip::new("Turn", "Drag around it: change Turn")
    );
}
