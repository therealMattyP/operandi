//! Shading tab: the Texture Locator sub-tab of a texture layer (#140):
//! the locator item's transform and projection settings.
use super::gang::{self, GangState, Ganged};
use super::properties::mixed_pick;
use super::*;
use operandi_core::scene::Transform;
use operandi_core::texture_locator::TextureLocator;
use std::cell::RefCell;

/// A Texture Locator's settings and transform: what its tab edits, and
/// what several selected layers' locators share (MLE-08).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct LocatorPair {
    settings: TextureLocator,
    transform: Transform,
}

thread_local! {
    static LOCATORS: RefCell<Option<GangState<LocatorPair>>> = const { RefCell::new(None) };
}

impl Ganged for LocatorPair {
    fn with_state<R>(f: impl FnOnce(&mut Option<GangState<Self>>) -> R) -> R {
        LOCATORS.with(|s| f(&mut s.borrow_mut()))
    }
}

/// The next locator row shows the setting `get` finds.
fn mark<V: Clone + PartialEq + 'static>(get: fn(&mut TextureLocator) -> &mut V) {
    // A fn pointer can't capture `get`; the row's copy does.
    gang::custom::<LocatorPair>(Box::new(move |from, to| {
        let a = get(&mut from.settings.clone()).clone();
        let b = get(&mut to.settings);
        if *b == a {
            return false;
        }
        *b = a;
        true
    }));
}

/// The next locator row shows item `k` of the setting `get` finds.
fn mark_item<A, V>(get: fn(&mut TextureLocator) -> &mut A, k: usize)
where
    A: std::ops::IndexMut<usize, Output = V> + 'static,
    V: Clone + PartialEq + 'static,
{
    gang::custom::<LocatorPair>(Box::new(move |from, to| {
        let a = get(&mut from.settings.clone())[k].clone();
        let b = &mut get(&mut to.settings)[k];
        if *b == a {
            return false;
        }
        *b = a;
        true
    }));
}

/// Hover text of settings stored with the scene that don't render yet
/// (stage 1).
const STORED: &str = "Stored with the scene; renders in a later stage";
/// Why Repeat U and V are greyed out (UIC-92).
const NO_REPEATS: &str = "This Projection Type doesn't use Repeat. Change Size instead";

/// A Texture Locator number field. True while a drag continues, so one
/// drag is one undo step.
fn locator_drag(
    ui: &mut Ui,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    suffix: &str,
) -> bool {
    let field = crate::numeric_tab::DragValue::new(v)
        .range(range)
        .speed(speed)
        .max_decimals(4);
    // Metres read units ("25 mm") and show the Distance Units.
    let field = if suffix == " m" {
        field.distance()
    } else {
        field.suffix(suffix.to_owned())
    };
    let r = ui.add(field);
    r.dragged() && !r.drag_started()
}

/// One transform group's rows (Position, Rotation or Size): one row per
/// component (UIC-114) and the group's link button on the first
/// (UIC-56, #78). `scale` turns stored values into shown ones. True while
/// a drag continues.
#[allow(clippy::too_many_arguments)]
fn locator_vector(
    ui: &mut Ui,
    label: &str,
    v: &mut glam::DVec3,
    range: std::ops::RangeInclusive<f64>,
    scale: f64,
    suffix: &str,
    mode: &mut crate::link_mode::LinkMode,
    link_rects: &mut Vec<(String, egui::Rect)>,
    group: fn(&mut LocatorPair) -> &mut glam::DVec3,
) -> bool {
    let mut dragging = false;
    // UIC-114: one row per component (issue #6: three fields on one
    // row ran past the panel's edge).
    crate::option_row::vector(ui, label, &["X", "Y", "Z"], "", |ui, k| {
        let mut x = v[k] * scale;
        // #140: every row keeps the link button's space, so the X,
        // Y and Z fields share one width and one left edge (as the
        // item transform's rows do); only the first row draws the
        // button. The field is held to the rest: the row's fill
        // width would otherwise stretch it over the label.
        let (link, rest) = crate::link_mode::LinkMode::split(ui.available_rect_before_wrap());
        if k == 0 {
            link_rects.push((format!("locator-{}-link", label.to_lowercase()), link));
            if crate::link_mode::button(ui, link, *mode).clicked() {
                *mode = mode.next();
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(rest), |ui| {
            ui.spacing_mut().interact_size.x = rest.width();
            gang::item::<LocatorPair, _, f64>(group, k);
            dragging |= locator_drag(ui, &mut x, range.clone(), 0.01, suffix);
        });
        if (x / scale - v[k]).abs() > 1e-12 {
            let new = mode.apply(v.to_array(), k, x / scale);
            *v = glam::DVec3::from_array(new);
        }
    });
    dragging
}

impl Operandi {
    /// The Texture Locator sub-tab: the layer's locator item's transform and
    /// projection settings. Settings marked "stored" don't render yet
    /// (stage 1).
    pub(super) fn texture_locator_properties(&mut self, ui: &mut Ui, node: &Node, nodes: &[Node]) {
        let NodeKind::Texture(t) = &node.kind else {
            return;
        };
        let Some((locator, primary)) = t.locator.and_then(|id| self.locator_pair(id)) else {
            ui.weak("This layer has no Texture Locator; pick one on the Layer tab");
            return;
        };
        // MLE-08: every selected texture layer's locator, each once, with
        // the first selected layer placed by it (for Auto Size).
        let mut targets: Vec<(u64, NodeId)> = vec![(locator, node.id)];
        for n in nodes {
            if let NodeKind::Texture(t) = &n.kind
                && let Some(id) = t.locator
                && !targets.iter().any(|(l, _)| *l == id)
                && self.locator_pair(id).is_some()
            {
                targets.push((id, n.id));
            }
        }
        let others: Vec<(u64, LocatorPair)> = targets[1..]
            .iter()
            .filter_map(|(id, _)| self.locator_pair(*id))
            .collect();
        match others.len() {
            0 => {
                let name = self.editor.scene.item(locator).map(|i| i.name.clone());
                ui.weak(name.unwrap_or_default());
            }
            n => {
                ui.weak(format!("{} Texture Locators", n + 1));
            }
        }
        let gang = !others.is_empty();
        if gang {
            let pairs = others.iter().map(|(_, p)| p.clone()).collect();
            gang::begin(primary.clone(), pairs, None);
        }
        let mut s = primary.settings.clone();
        let mut tr = primary.transform.clone();
        let repeats = primary.settings.reads_repeats()
            || others.iter().any(|(_, p)| p.settings.reads_repeats());
        // Set while a drag continues, so one drag is one undo step.
        let mut dragging = self.locator_transform_rows(ui, &mut tr);
        let auto_size = locator_auto_size_row(ui);
        ui.separator();
        dragging |= self.locator_projection_rows(ui, &mut s, repeats);
        ui.separator();
        dragging |= locator_falloff_rows(ui, &mut s);
        self.locator_item_rows(ui, &mut s);
        let forced = if gang {
            gang::end::<LocatorPair>()
        } else {
            Vec::new()
        };
        let edited = LocatorPair {
            settings: s,
            transform: tr,
        };
        let pairs: Vec<LocatorPair> = others.iter().map(|(_, p)| p.clone()).collect();
        // A Texture Locator's X, Y and Z are separate values: a Position X
        // edit keeps each locator's own Y and Z.
        let changed = gang::spread(&primary, &edited, &pairs, &forced, true, |_, _| true);
        let mut writes: Vec<(u64, LocatorPair)> = Vec::new();
        if edited != primary {
            writes.push((locator, edited));
        }
        for (k, pair) in changed {
            writes.push((others[k].0, pair));
        }
        self.one_step(|app| {
            for (locator, pair) in writes {
                app.run(Command::ShaderTree(ShaderTreeEdit::SetLocator {
                    locator,
                    settings: Box::new(pair.settings),
                    transform: pair.transform,
                    continuing: dragging,
                }));
            }
            if auto_size {
                for (_, layer) in &targets {
                    app.run(Command::ShaderTree(ShaderTreeEdit::AutoSize {
                        layer: *layer,
                    }));
                }
            }
        });
    }

    /// Texture Locator item `id`'s settings and transform.
    fn locator_pair(&self, id: u64) -> Option<(u64, LocatorPair)> {
        let item = self.editor.scene.item(id)?;
        Some((
            id,
            LocatorPair {
                settings: item.texture_locator()?.clone(),
                transform: item.transform.clone(),
            },
        ))
    }

    /// Position, Rotation, Rotation Order and Size. True while a drag
    /// continues.
    fn locator_transform_rows(&mut self, ui: &mut Ui, tr: &mut Transform) -> bool {
        let link = |key: &str| {
            self.link_modes
                .get(&format!("locator-{key}"))
                .copied()
                .unwrap_or_default()
        };
        let (mut lp, mut lr, mut ls) = (link("position"), link("rotation"), link("size"));
        let mut link_rects = Vec::new();
        let mut dragging = locator_vector(
            ui,
            "Position",
            &mut tr.translation,
            -1e9..=1e9,
            1.,
            " m",
            &mut lp,
            &mut link_rects,
            |p| &mut p.transform.translation,
        );
        dragging |= locator_vector(
            ui,
            "Rotation",
            &mut tr.rotation,
            -1e6..=1e6,
            180. / std::f64::consts::PI,
            "°",
            &mut lr,
            &mut link_rects,
            |p| &mut p.transform.rotation,
        );
        gang::custom::<LocatorPair>(Box::new(|from, to| {
            let order = from.transform.rotation_order();
            if to.transform.rotation_order() == order {
                return false;
            }
            to.transform.set_rotation_order(order);
            true
        }));
        rotation_order_row(ui, "locator-rotation-order", tr);
        // Planar spec: Size stops at 0.001 m.
        dragging |= locator_vector(
            ui,
            "Size",
            &mut tr.scale,
            operandi_core::texture_locator::MIN_SIZE..=1e8,
            1.,
            " m",
            &mut ls,
            &mut link_rects,
            |p| &mut p.transform.scale,
        );
        for (key, mode) in [("position", lp), ("rotation", lr), ("size", ls)] {
            self.link_modes.insert(format!("locator-{key}"), mode);
        }
        // For tests and the help pointer, as other fields' rects.
        self.field_rects.extend(link_rects);
        dragging
    }

    /// Projection Type and Axis, the repeats, UV Map and Rotation and the
    /// World switches. `repeats` is off when nothing reads Repeat U and V.
    /// True while a drag continues.
    fn locator_projection_rows(&self, ui: &mut Ui, s: &mut TextureLocator, repeats: bool) -> bool {
        let mut dragging = false;
        mark(|s| &mut s.projection);
        crate::option_row::field_row(ui, "Projection Type", |ui| {
            enum_combo(
                ui,
                "locator-projection",
                Projection::ALL,
                &mut s.projection,
                |p| p.label(),
            );
        });
        if s.projection == Projection::Front
            && self
                .editor
                .scene
                .front_matrix(s.projection_camera)
                .is_none()
        {
            ui.weak("No camera to project from: renders as UV Map");
        }
        ui.gated_ui(
            crate::unavailable::unless(uses_axis(s.projection), "This Projection Type has no axis"),
            |ui| {
                mark(|s| &mut s.axis);
                crate::option_row::field_row(ui, "Projection Axis", |ui| {
                    let shown = ["X", "Y", "Z"][usize::from(s.axis.min(2))].to_owned();
                    let choices = ["X", "Y", "Z"]
                        .into_iter()
                        .enumerate()
                        .map(|(k, name)| (k as u8, name));
                    mixed_pick(ui, "locator-axis", shown, &mut s.axis, choices);
                });
            },
        );
        for (k, label) in ["Horizontal Repeat", "Vertical Repeat"]
            .into_iter()
            .enumerate()
        {
            mark_item(|s| &mut s.tiling, k);
            crate::option_row::field_row(ui, label, |ui| {
                enum_combo(
                    ui,
                    &format!("locator-tiling-{k}"),
                    Tiling::ALL,
                    &mut s.tiling[k],
                    |t| t.label(),
                );
            });
        }
        ui.gated_ui(crate::unavailable::unless(repeats, NO_REPEATS), |ui| {
            for (k, label) in ["Repeat U", "Repeat V"].into_iter().enumerate() {
                mark_item(|s| &mut s.repeat, k);
                crate::option_row::field_row(ui, label, |ui| {
                    dragging |= locator_drag(ui, &mut s.repeat[k], -1e6..=1e6, 0.01, "");
                });
            }
        });
        let uv_maps: BTreeSet<String> = self
            .editor
            .scene
            .items
            .iter()
            .flat_map(|i| i.mesh.uv_maps.keys().cloned())
            .collect();
        mark(|s| &mut s.uv_map);
        crate::option_row::field_row(ui, "UV Map", |ui| {
            let shown = s.uv_map.clone().unwrap_or_else(|| "(none)".into());
            let choices = std::iter::once((None, "(none)")).chain(
                uv_maps
                    .iter()
                    .map(|name| (Some(name.clone()), name.as_str())),
            );
            mixed_pick(ui, "locator-uv-map", shown, &mut s.uv_map, choices);
        });
        mark(|s| &mut s.uv_rotation);
        crate::option_row::field_row(ui, "UV Rotation", |ui| {
            dragging |= locator_drag(ui, &mut s.uv_rotation, -1e6..=1e6, 0.5, "°");
        });
        mark(|s| &mut s.world_coordinates);
        crate::option_row::check(ui, "World Coordinates", &mut s.world_coordinates);
        mark(|s| &mut s.world_transforms);
        crate::option_row::check(ui, "World Transforms", &mut s.world_transforms)
            .on_hover_text(STORED);
        dragging
    }

    /// Particle Source, Texture Instancer and Projection Camera.
    fn locator_item_rows(&self, ui: &mut Ui, s: &mut TextureLocator) {
        let items: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.is_mesh())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        mark(|s| &mut s.particle_source);
        crate::option_row::field_row(ui, "Particle Source", |ui| {
            let shown = s.particle_source.map_or("(none)".to_owned(), |id| {
                items
                    .iter()
                    .find(|(i, _)| *i == id)
                    .map_or("(missing)".to_owned(), |(_, n)| n.clone())
            });
            let choices = std::iter::once((None, "(none)"))
                .chain(items.iter().map(|(id, name)| (Some(*id), name.as_str())));
            mixed_pick(
                ui,
                "locator-particles",
                shown,
                &mut s.particle_source,
                choices,
            );
        })
        .response
        .on_hover_text(STORED);
        // Stored only: the Texture Replicator.
        mark(|s| &mut s.replicator);
        crate::option_row::field_row(ui, "Texture Instancer", |ui| {
            item_combo(ui, "locator-replicator", &mut s.replicator, &items);
        })
        .response
        .on_hover_text(STORED);
        // Front's Projection Camera (TL-Q30); greyed for other types
        // (UIC-92).
        let cameras: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.camera.is_some())
            .map(|i| (i.id, i.name.clone()))
            .collect();
        ui.gated_ui(
            crate::unavailable::unless(
                s.projection == Projection::Front,
                "Only Front projects from a camera",
            ),
            |ui| {
                mark(|s| &mut s.projection_camera);
                crate::option_row::field_row(ui, "Projection Camera", |ui| {
                    item_combo(ui, "locator-camera", &mut s.projection_camera, &cameras);
                })
                .response
                .on_hover_text("The camera Front projects from; (none) uses the render camera");
            },
        );
    }
}

/// The Auto Size button's row. True when it was clicked.
fn locator_auto_size_row(ui: &mut Ui) -> bool {
    let mut auto_size = false;
    crate::option_row::row(ui, "", |ui| {
        if ui
            .button("Auto Size")
            .on_hover_text(
                "Centre the locator on the surfaces this layer applies to and size it to them",
            )
            .clicked()
        {
            auto_size = true;
        }
    });
    auto_size
}

/// Front Culling, Triplanar Blending, the random offsets, falloff,
/// tangents and Real World Size. True while a drag continues.
fn locator_falloff_rows(ui: &mut Ui, s: &mut TextureLocator) -> bool {
    let mut dragging = false;
    mark(|s| &mut s.front_culling);
    crate::option_row::field_row(ui, "Front Culling", |ui| {
        enum_combo(
            ui,
            "locator-culling",
            FrontCulling::ALL,
            &mut s.front_culling,
            |c| c.label(),
        );
    })
    .response
    .on_hover_text("Renders with Planar projection");
    mark(|s| &mut s.triplanar_hardness);
    crate::option_row::field_row(ui, "Triplanar Blending Hardness", |ui| {
        dragging |= percent(ui, &mut s.triplanar_hardness, 0.);
    })
    .response
    .on_hover_text("0 % blends softly; 100 % switches hard, like Cubic");
    mark(|s| &mut s.random_offsets);
    crate::option_row::field_row(ui, "Random Offsets", |ui| {
        enum_combo(
            ui,
            "locator-random",
            RandomOffsets::ALL,
            &mut s.random_offsets,
            |r| r.label(),
        );
    })
    .response
    .on_hover_text(STORED);
    mark(|s| &mut s.random_strength);
    crate::option_row::field_row(ui, "Texture Offset Strength", |ui| {
        dragging |= locator_drag(ui, &mut s.random_strength, 0.0..=10.0, 0.01, "");
    })
    .response
    .on_hover_text(STORED);
    mark(|s| &mut s.falloff_type);
    crate::option_row::field_row(ui, "Falloff Type", |ui| {
        enum_combo(
            ui,
            "locator-falloff",
            FalloffType::ALL,
            &mut s.falloff_type,
            |f| f.label(),
        );
    })
    .response
    .on_hover_text("Fades the layer with distance from the locator centre");
    crate::option_row::vector(
        ui,
        "Falloff",
        &["X", "Y", "Z"],
        "0 is off; the layer is gone at Size / Falloff from the centre",
        |ui, k| {
            mark_item(|s| &mut s.falloff, k);
            dragging |= locator_drag(ui, &mut s.falloff[k], 0.0..=1e9, 0.01, "");
        },
    );
    mark(|s| &mut s.tangent);
    crate::option_row::field_row(ui, "Tangent Type", |ui| {
        enum_combo(
            ui,
            "locator-tangent",
            TangentType::ALL,
            &mut s.tangent,
            |t| t.label(),
        );
    })
    .response
    .on_hover_text(
        "How a texture bake measures a normal map's green: along V as the UVs run, or at right \
         angles to U. They differ on skewed UVs. Renders don't read it",
    );
    mark(|s| &mut s.real_world_size);
    crate::option_row::check(ui, "Real World Size", &mut s.real_world_size).on_hover_text(STORED);
    crate::option_row::vector(ui, "Real World Size", &["X", "Y"], STORED, |ui, k| {
        mark_item(|s| &mut s.real_world_size_xy, k);
        dragging |= locator_drag(ui, &mut s.real_world_size_xy[k], 1e-6..=1e6, 0.01, " m");
    });
    dragging
}
