//! Node graph 1.12: a compact node, group or stack shows its whole name
//! (NG-75a), on the rig page through real egui frames.
use super::schematic_canvas_tests::Rig;
use crate::controls::typography;
use eframe::egui::epaint::Shape;
use eframe::egui::{self, Color32, Context, FontId, RawInput};
use operandi_core::Command;
use operandi_core::title_metrics::{TITLE_SIZE, title_width};

/// Text the table must cover: every printable ASCII character alone and
/// a few names.
fn samples() -> Vec<String> {
    let mut out: Vec<String> = (' '..='~').map(String::from).collect();
    out.extend(
        [
            "Sphere",
            "Locator",
            "MMMMMMMMMM",
            "Transform Group 12",
            "éàü",
            "日本",
        ]
        .map(String::from),
    );
    out
}

fn widest_miss(ctx: &Context) -> Option<(String, f32, f32)> {
    let mut miss = None;
    let _ = ctx.run(RawInput::default(), |ctx| {
        for s in samples() {
            let font = FontId::proportional(TITLE_SIZE);
            let drawn =
                ctx.fonts_mut(|f| f.layout_no_wrap(s.clone(), font, Color32::WHITE).size().x);
            let table = title_width(&s);
            if drawn > table + 0.01 {
                miss = Some((s, drawn, table));
            }
        }
    });
    miss
}

#[test]
fn ng75a_the_title_table_is_never_narrower_than_either_ui_font() {
    let portable = Context::default();
    portable.set_fonts(egui::FontDefinitions::default());
    assert_eq!(widest_miss(&portable), None, "egui's Ubuntu-Light");
    let path = std::path::Path::new(typography::MACOS_FONT);
    if path.exists() {
        let mac = Context::default();
        typography::install_from(&mac, path, "Lucida Grande");
        assert!(typography::report(&mac).fallback.is_none());
        assert_eq!(widest_miss(&mac), None, "Lucida Grande");
    }
}

const LONG: &str = "Left Arm Upper Twist Controller Long Name";

/// The rig page compact, flowing as `flow` says, with the first item
/// renamed to [`LONG`].
fn compact_rig(flow: &str) -> Rig {
    rig_shown("compact", flow)
}

/// The rig page shown as `display` says, flowing as `flow` says, with the
/// first item renamed to [`LONG`].
fn rig_shown(display: &str, flow: &str) -> Rig {
    let mut rig = Rig::new();
    let id = rig.s.ids[0];
    let a = &mut rig.s.a;
    a.editor.scene.item_mut(id).unwrap().name = LONG.into();
    let ws = a.editor.scene.animation.rig.workspaces[0].id;
    a.execute(&format!(
        "operandi.rig.schematicDisplay workspace:{ws} display:{display}"
    ));
    a.execute(&format!(
        "operandi.rig.schematicFlow workspace:{ws} flow:{flow}"
    ));
    rig.frame(vec![]);
    rig
}

/// Whether the canvas draws `name` and whether it's cut with "…".
fn drawn(rig: &mut Rig, name: &str) -> Option<bool> {
    let (shapes, _) = rig.frame(vec![]);
    shapes.iter().find_map(|s| match s {
        Shape::Text(t) if t.galley.text() == name => Some(t.galley.elided),
        _ => None,
    })
}

#[test]
fn ng75a_a_long_name_shows_whole_on_a_compact_page_in_both_flows() {
    for flow in ["horizontal", "vertical"] {
        let mut rig = compact_rig(flow);
        assert_eq!(drawn(&mut rig, LONG), Some(false), "{flow}: cut or missing");
        for zoom in [0.3, 0.6, 1.4] {
            let page = rig.s.a.schematic.page.unwrap();
            let (pan, _) = rig.s.a.schematic.view(page);
            rig.s.a.schematic.set_view(page, pan, zoom);
            assert_eq!(drawn(&mut rig, LONG), Some(false), "{flow} at {zoom}");
        }
    }
}

#[test]
fn ng75a_a_node_carrying_a_stack_holds_its_name_mark_and_go_in_button() {
    let mut rig = compact_rig("vertical");
    let id = rig.s.ids[0];
    let a = &mut rig.s.a;
    a.execute(&format!("select.item item:{id}"));
    a.editor
        .dispatch(Command::MeshOpCreate("prim.cube.item".into()))
        .unwrap();
    rig.frame(vec![]);
    assert_eq!(drawn(&mut rig, LONG), Some(false));
    // Arrange is told the node's drawn size, so it makes room for it.
    let flow = rig.s.a.frame_flow();
    let (_, sizes) = rig.s.a.frames_for_arrange(flow);
    assert!(sizes.contains(&format!("item:{id}@")), "{sizes}");
}

#[test]
fn ng75a_a_short_name_keeps_the_least_compact_width() {
    use operandi_core::schematic_layout::compact_name_width;
    assert_eq!(compact_name_width("S", true), 80.);
    assert!(compact_name_width(LONG, true) > 170.);
}

#[test]
fn ng75a_a_long_name_shows_whole_on_an_expanded_page_too() {
    use operandi_core::schematic_layout::{Metrics, expanded_size, name_room};
    for flow in ["horizontal", "vertical"] {
        let mut rig = rig_shown("expanded", flow);
        assert_eq!(drawn(&mut rig, LONG), Some(false), "{flow}: cut or missing");
    }
    // A short name keeps the usual expanded width.
    let m = Metrics::default();
    assert!(name_room("Mesh", true) < m.node_w);
    assert!(name_room(LONG, true) > m.node_w);
    let mut rig = rig_shown("expanded", "horizontal");
    let view = rig.s.a.schematic.shown_page_view().unwrap().clone();
    let n = view
        .schematic
        .nodes
        .iter()
        .find(|n| n.label == LONG)
        .unwrap();
    assert_eq!(expanded_size(n, &m)[0], name_room(LONG, true));
    rig.frame(vec![]);
}
