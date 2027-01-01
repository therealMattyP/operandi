//! A kit's Shading Model on a Material: a choice only while the scene uses
//! the kit's renderer, one undo step, its rows among the Material's, and
//! Principled everywhere else with nothing lost.
use crate::tests::{box_app, draw, pointer};
use crate::*;
use operandi_core::kit_manifest::KitManifest;
use operandi_core::kits::kit_materials::{self, KitMaterialKind};
use operandi_core::shader_tree::{NodeKind, ShadingModel};
use serde_json::json;

const SIZE: Vec2 = vec2(1440., 1400.);
const MATERIAL: u64 = 4;
const RENDERER: &str = "shadekit.metal";
const MANIFEST: &str = r#"
[kit]
id = "shadekit"
name = "Shade Test"
version = "0.1.0"
api_version = 3
licence = "GPL-3.0-or-later"
[[renderer]]
name = "metal"
label = "Shade"
outputs = ["combined"]
[renderer.helper]
macos-aarch64 = "bin/helper"
[[material]]
name = "velvet"
label = "Velvet"
renderer = "shadekit.metal"
unused = ["Clearcoat Bump", "Refraction Roughness"]
[[material.field]]
key = "velvet_weight"
label = "Base Weight"
kind = "percent"
default = 1.0
after = "Diffuse Color"
"#;

struct Panel {
    app: Operandi,
    ctx: Context,
    previous: Vec<KitMaterialKind>,
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Panel {
    fn drop(&mut self) {
        kit_materials::set_kit_material_kinds(std::mem::take(&mut self.previous));
    }
}

impl Panel {
    fn new() -> Self {
        let mut app = box_app();
        let ctx = Context::default();
        theme::install(&ctx);
        app.upper_frame.show_page(1);
        app.shading.selected = vec![MATERIAL];
        app.properties_tab = crate::material_layout::MATERIAL_REF_TAB.into();
        let turn = crate::render_kit_tests::TABLE.lock();
        let turn = turn.unwrap_or_else(|e| e.into_inner());
        let previous = kit_materials::kit_material_kinds();
        let mut p = Self {
            app,
            ctx,
            previous,
            _turn: turn,
        };
        Self::kit(true);
        p.texts();
        p
    }

    fn kit(on: bool) {
        let m = KitManifest::parse(MANIFEST).unwrap();
        kit_materials::set_kit_material_kinds(if on {
            KitMaterialKind::of_kit("shadekit", &m)
        } else {
            vec![]
        });
    }

    fn drawn(&mut self) -> Vec<(String, Pos2)> {
        draw(&mut self.app, &self.ctx, SIZE, vec![]);
        draw(&mut self.app, &self.ctx, SIZE, vec![])
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.job.text.clone(), t.visual_bounding_rect().center()))
                }
                _ => None,
            })
            .collect()
    }

    fn texts(&mut self) -> Vec<String> {
        self.drawn().into_iter().map(|(t, _)| t).collect()
    }

    fn has(&mut self, text: &str) -> bool {
        self.texts().iter().any(|t| t == text)
    }

    /// Clicks the last text drawn as `text`: a menu's is over the panel's.
    #[track_caller]
    fn click(&mut self, text: &str) {
        let all = self.drawn();
        let at = all.iter().rev().find(|(t, _)| t == text);
        let at = match at {
            Some(at) => at.1,
            None => panic!("no {text}"),
        };
        let events = vec![
            Event::PointerMoved(at),
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ];
        draw(&mut self.app, &self.ctx, SIZE, events);
        // A menu that closed fades out first.
        for _ in 0..20 {
            draw(&mut self.app, &self.ctx, SIZE, vec![]);
        }
    }

    fn kit_values(&self) -> Option<serde_json::Value> {
        let node = self.app.editor.scene.shader_tree.get(MATERIAL).unwrap();
        node.extras.kit.as_ref().map(|k| k.values.clone())
    }

    fn model(&self) -> ShadingModel {
        let node = self.app.editor.scene.shader_tree.get(MATERIAL).unwrap();
        let NodeKind::Material(m) = &node.kind else {
            panic!("a Material");
        };
        m.shading_model
    }

    fn set_weight(&mut self, weight: f64) {
        let tree = &mut self.app.editor.scene.shader_tree;
        let node = tree.get(MATERIAL).unwrap().clone();
        let node = kit_materials::with_value(&node, "velvet_weight", json!(weight)).unwrap();
        tree.replace(node).unwrap();
    }
}

#[test]
fn a_kit_s_shader_is_a_shading_model_while_its_renderer_is_chosen() {
    let mut p = Panel::new();
    // Another renderer: Operandi's own models alone.
    p.click("Principled");
    assert!(p.has("Physically Based"));
    assert!(!p.has("Velvet"));
    p.click("Physically Based");
    assert_eq!(p.model(), ShadingModel::PhysicallyBased);

    p.app.editor.scene.render.renderer = RENDERER.into();
    let before = p.app.editor.history.undo.len();
    p.click("Physically Based");
    p.click("Velvet");
    assert_eq!(p.kit_values(), Some(json!({"velvet_weight": 1.0})));
    assert_eq!(p.model(), ShadingModel::Principled);
    assert_eq!(p.app.editor.history.undo.len(), before + 1, "one step");
    let shown = p.texts();
    let at = |t: &str| shown.iter().position(|x| x == t);
    // The Material's rows stay; the kit's sits where it says.
    assert!(at("Diffuse Color") < at("Base Weight") && at("Base Weight") < at("Metallic"));
    assert!(at("Clearcoat Bump").is_none() && at("Clearcoat Amount").is_some());

    // Trying another model and coming back keeps the kit's values.
    p.set_weight(0.5);
    p.click("Velvet");
    p.click("Traditional");
    assert_eq!(p.kit_values(), None);
    assert!(p.has("Clearcoat Bump") && !p.has("Base Weight"));
    p.click("Traditional");
    p.click("Velvet");
    assert_eq!(p.kit_values(), Some(json!({"velvet_weight": 0.5})));
    p.app.run(Command::Undo);
    assert_eq!(
        (p.kit_values(), p.model()),
        (None, ShadingModel::Traditional)
    );
}

#[test]
fn another_renderer_or_no_kit_shows_principled_and_loses_nothing() {
    let mut p = Panel::new();
    p.app.editor.scene.render.renderer = RENDERER.into();
    p.click("Principled");
    p.click("Velvet");
    p.set_weight(0.5);
    let kept = Some(json!({"velvet_weight": 0.5}));

    p.app.editor.scene.render.renderer = "cycles".into();
    assert!(p.has("Velvet (Shade Test)"));
    assert!(p.has("Clearcoat Bump") && !p.has("Base Weight"));
    assert_eq!(p.kit_values(), kept);

    Panel::kit(false);
    assert!(p.has("shadekit.velvet"));
    assert!(p.has("Clearcoat Bump") && p.has("Diffuse Color"));
    assert!(
        p.texts()
            .iter()
            .any(|t| t.contains("renders as Principled"))
    );
    assert_eq!(p.kit_values(), kept);
    // It can be let go without the kit.
    p.click("shadekit.velvet");
    p.click("Principled");
    assert_eq!(p.kit_values(), None);
}
