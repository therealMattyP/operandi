//! Viewport Properties: the panel's tabs and rows, reading and writing a view's settings.
use super::*;

/// Camera Item's first choice: the camera Camera view picks by itself.
const CURRENT_SELECTION: &str = "(Current Selection)";

/// The overlay choices, in dropdown order.
const OVERLAYS: [(Overlay, &str); 3] = [
    (Overlay::None, "None"),
    (Overlay::Uniform, "Uniform"),
    (Overlay::Colored, "Colored"),
];
/// Show Grid: (`grid`, `grid_follows_work_plane`) per choice.
pub(super) const SHOW_GRID: [((bool, bool), &str); 3] = [
    ((true, false), "Always"),
    ((true, true), "Inactive Work Plane"),
    ((false, false), "Never"),
];
pub(super) const SHOW_WORK_PLANE: [(WorkPlaneShow, &str); 3] = [
    (WorkPlaneShow::Always, "Always"),
    (WorkPlaneShow::Active, "Active"),
    (WorkPlaneShow::Never, "Never"),
];
const SHOW_MARKS: [(MarkShow, &str); 3] = [
    (MarkShow::None, "None"),
    (MarkShow::Selected, "Selected"),
    (MarkShow::All, "All"),
];
const TRACKBALL: [(Option<bool>, &str); 3] = [
    (None, "Use Preference"),
    (Some(true), "On"),
    (Some(false), "Off"),
];
const BACKGROUNDS: [(Background, &str); 3] = [
    (Background::None, "None"),
    (Background::Gradient, "Gradient"),
    (Background::Environment, "Environment"),
];

fn index_of<T: PartialEq>(choices: &[(T, &str)], value: &T) -> usize {
    choices.iter().position(|(v, _)| v == value).unwrap_or(0)
}
pub(super) fn names<T>(choices: &[(T, &'static str)]) -> Vec<&'static str> {
    choices.iter().map(|(_, n)| *n).collect()
}

/// The display styles, in the header menu's order.
pub(super) fn style_index(style: Style) -> usize {
    Style::ALL.iter().position(|&s| s == style).unwrap_or(0)
}
/// Every style but Wireframe, for "greyed when the style is Wireframe".
fn filled_styles() -> Vec<usize> {
    (0..Style::ALL.len())
        .filter(|&i| Style::ALL[i] != Style::Wireframe)
        .collect()
}

/// A colour stored as 8-bit sRGB (what the theme and `Group::wire_color`
/// hold) as the colour field's linear values, and back.
pub(super) fn linear(rgb: [u8; 3]) -> [f64; 3] {
    let c = egui::Rgba::from(Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
    [c.r(), c.g(), c.b()].map(f64::from)
}
pub(super) fn encoded(rgb: [f64; 3]) -> [u8; 3] {
    let [r, g, b] = rgb.map(|c| c.clamp(0., 1.) as f32);
    let c = Color32::from(egui::Rgba::from_rgb(r, g, b));
    [c.r(), c.g(), c.b()]
}
pub(super) fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}

/// The view type choices: every view, plus Camera when the scene has one
/// to look through (or the view already does).
fn view_kinds(camera: bool) -> Vec<(Option<View>, &'static str)> {
    let mut kinds = vec![
        (Some(View::Perspective), "Perspective"),
        (Some(View::Orthographic), "Orthographic"),
        (Some(View::Top), "Top"),
        (Some(View::Bottom), "Bottom"),
        (Some(View::Front), "Front"),
        (Some(View::Back), "Back"),
        (Some(View::Left), "Left"),
        (Some(View::Right), "Right"),
    ];
    if camera {
        kinds.push((None, "Camera"));
    }
    kinds
}

/// One mesh group's Shading rows (Active or Inactive Meshes). `enabled` is
/// the inactive tab's override condition (the overrides grey the
/// rest of the tab).
fn shading_rows(active: bool, enabled: Option<When>) -> Vec<Row> {
    let k = |name| key::group(active, name);
    // `When` names keys as `&'static str`; the two groups' keys are fixed.
    let style: &'static str = if active {
        "active.style"
    } else {
        "inactive.style"
    };
    let overlay: &'static str = if active {
        "active.overlay"
    } else {
        "inactive.overlay"
    };
    let with = |w: When| match &enabled {
        Some(e) => When::All(vec![e.clone(), w]),
        None => w,
    };
    let always = enabled.clone().unwrap_or(When::Always);
    let whose = if active {
        "this view's active (selected) meshes"
    } else {
        "this view's inactive (visible, unselected) meshes"
    };
    let styles: Vec<&str> = Style::ALL.iter().map(|s| s.label()).collect();
    vec![
        Row::choice(&k(key::STYLE), "Shading Style", &styles, 0)
            .when(always.clone())
            .tip(if active {
                "How this view fills its active meshes; the same setting as the view header's shading button".to_owned()
            } else {
                format!("How {whose} fill")
            })
            .not_channel(),
        Row::choice(&k(key::OVERLAY), "Wireframe Overlay", &names(&OVERLAYS), 0)
            .when(with(When::ChoiceIn(style, filled_styles())))
            .tip(format!(
                "The wire drawn over the fill of {whose} (none with the Wireframe style)"
            ))
            .not_channel(),
        Row::number(&k(key::OPACITY), "Wireframe Opacity", Unit::Percent, f64::from(view_display::WIRE_OPACITY))
            .range(0., 100.)
            .when(with(When::All(vec![
                When::ChoiceIn(style, filled_styles()),
                When::ChoiceIn(overlay, vec![1, 2]),
            ])))
            .tip("How strongly the wire overlay shows")
            .not_channel(),
        Row::colour(&k(key::WIRE_COLOR), "Wireframe Color", [0.; 3])
            .when(always.clone())
            .tip(if active {
                "The plain wire's colour in this view; follows the theme's Wireframe until you change it"
            } else {
                "The plain wire's colour in this view; follows the theme's Inactive Wireframe until you change it. Locked, seam, crease and selection edges keep their own colours"
            })
            .not_channel(),
        Row::check(&k(key::SMOOTH_SHADE), "Smooth Shade", true)
            .when(always)
            .tip("Off: flat polygons in this view only (renders are unchanged)")
            .not_channel(),
    ]
}

/// The Transparency Mode choices, in dropdown order.
const TRANSPARENCY_MODES: [(TransparencyMode, &str); 3] = [
    (TransparencyMode::Normal, "Normal"),
    (TransparencyMode::Ghost, "Ghost"),
    (TransparencyMode::XRay, "X-Ray"),
];

/// One mesh group's Transparency Overrides rows (VP-80). Everything greys
/// with the Wireframe style or while Transparency Mode is Normal; Front
/// rows grey in X-Ray (the front polygons are clear); Overlay is on the
/// Active Meshes tab only. `enabled` as in `shading_rows`.
fn transparency_rows(active: bool, enabled: Option<When>) -> Vec<Row> {
    let k = |name| key::group(active, name);
    let (style, mode): (&'static str, &'static str) = if active {
        ("active.style", "active.t_mode")
    } else {
        ("inactive.style", "inactive.t_mode")
    };
    let with = |w: When| match &enabled {
        Some(e) => When::All(vec![e.clone(), w]),
        None => w,
    };
    let filled = When::ChoiceIn(style, filled_styles());
    let see_through = with(When::All(vec![
        filled.clone(),
        When::ChoiceIn(mode, vec![1, 2]),
    ]));
    let ghost = with(When::All(vec![
        filled.clone(),
        When::ChoiceIn(mode, vec![1]),
    ]));
    let mut rows = vec![
        Row::choice(&k(key::T_MODE), "Transparency Mode", &names(&TRANSPARENCY_MODES), 0)
            .when(with(filled))
            .tip("Ghost: polygons facing you are see-through and tinted, those facing away solid. X-Ray: only the polygons facing away show. Not with the Wireframe style")
            .not_channel(),
        Row::colour(&k(key::T_FRONT_COLOR), "Front Polygon Color", [0.8; 3])
            .when(ghost.clone())
            .tip("The tint of polygons facing you")
            .not_channel(),
        Row::number(&k(key::T_FRONT_OPACITY), "Front Polygon Opacity", Unit::Percent, 25.)
            .range(0., 100.)
            .when(ghost)
            .tip("How solid the polygons facing you are")
            .not_channel(),
        Row::colour(&k(key::T_BACK_COLOR), "Back Polygon Color", [0.5; 3])
            .when(see_through.clone())
            .tip("The colour of polygons facing away")
            .not_channel(),
        Row::number(&k(key::T_BACK_OPACITY), "Back Polygon Opacity", Unit::Percent, 60.)
            .range(0., 100.)
            .when(see_through.clone())
            .tip("How solid the polygons facing away are")
            .not_channel(),
    ];
    if active {
        rows.push(
            Row::check(&k(key::T_OVERLAY), "Overlay", false)
                .when(see_through.clone())
                .tip("The see-through polygons draw over everything else in this view")
                .not_channel(),
        );
    }
    rows.push(
        Row::check(&k(key::T_FLAT), "Flat Shaded", false)
            .when(see_through)
            .tip("No lighting on the see-through polygons")
            .not_channel(),
    );
    rows
}

/// A plain on/off row of this panel (not an animatable channel).
fn view_check(k: &str, label: &str, tip: &str) -> Row {
    Row::check(k, label, false).tip(tip).not_channel()
}

/// The panel's tabs and rows, declared for the shared form (VP-40..46).
/// `camera`: the view type list offers Camera.
/// `cameras`: the scene's cameras' names for Camera Item (none: the row
/// is left out).
pub(super) fn panel_tabs(camera: bool, cameras: &[String]) -> Vec<panel::Tab> {
    vec![
        drawing_tab(camera, cameras),
        visibility_tab(),
        active_tab(),
        inactive_tab(),
        advanced_tab(),
    ]
}

/// The Drawing tab: view and shading, mouse control.
fn drawing_tab(camera: bool, cameras: &[String]) -> panel::Tab {
    use panel::{Section, Tab as PanelTab};
    let check = view_check;
    let kinds: Vec<&str> = view_kinds(camera).iter().map(|(_, n)| *n).collect();
    PanelTab::new(
        Tab::Drawing.label(),
        vec![Section::new(
            "View and Shading",
            vec![
                Row::choice(key::VIEW_TYPE, "View Type", &kinds, 0)
                    .tip("Same as the view header's menu")
                    .not_channel(),
                check(
                    key::CONTROLS,
                    "Show Viewport Controls and Information",
                    "Off hides the header's corner buttons and the view's information text; O still opens this",
                ),
                check(
                    key::INFO,
                    "Show View Information",
                    "The view and selection lines at the view's top left",
                )
                .when(When::Checked(key::CONTROLS)),
                check(
                    key::ITEM_MODE_WIREFRAME,
                    "Show Wireframe in Item Mode",
                    "Item mode: draw every mesh's wire over its fill",
                ),
                Row::choice(key::BACKGROUND, "Background", &names(&BACKGROUNDS), 0)
                    .tip("Flat, or a gradient from Gradient Top (Preferences > Display > Colors)")
                    .not_channel(),
            ]
            .into_iter()
            .chain((!cameras.is_empty()).then(|| {
                let mut choices = vec![CURRENT_SELECTION];
                choices.extend(cameras.iter().map(String::as_str));
                Row::choice(key::CAMERA_ITEM, "Camera Item", &choices, 0)
                    .tip("The camera this view looks through: the selected (or newest) camera, or one chosen here, which switches the view to Camera")
                    .not_channel()
            }))
            .collect(),
        ),
        Section::new(
            "Mouse Control",
            vec![
                // Provisional placement until spec v2.1 (PREF-Q7):
                // the view's own Trackball Rotation choice.
                Row::choice(key::TRACKBALL, "Trackball Rotation", &names(&TRACKBALL), 0)
                    .tip("Orbit in this view: free trackball, two-axis, or as in Preferences")
                    .not_channel(),
                check(
                    key::ORBIT_SELECTED,
                    "Orbit Selected",
                    "Orbit turns the view around the selection's centre instead of the view's centre",
                ),
            ],
        )],
    )
}

/// A Show Pivots or Show Centers row (GS-44).
fn mark_row(k: &str, label: &str, tip: &str) -> Row {
    Row::choice(k, label, &names(&SHOW_MARKS), 0)
        .tip(tip)
        .not_channel()
}

/// The Visibility tab: items, general and selection visibility, performance.
fn visibility_tab() -> panel::Tab {
    use panel::{Section, Tab as PanelTab};
    let check = view_check;
    PanelTab::new(
        Tab::Visibility.label(),
        vec![
            Section::new(
                "Item Visibility",
                vec![
                    check(key::LIGHTS, "Show Lights", "Draw lights in this view (off by default)"),
                    check(
                        key::SCENE_LIGHTING,
                        "Show Scene Lighting",
                        "On: the scene's lights light this view (Advanced style). Off: the view's own light does, which keeps it quick while placing lights",
                    ),
                    check(key::CAMERAS, "Show Cameras", "Draw cameras in this view (off by default)"),
                    check(key::LOCATORS, "Show Locators", "Draw group locators in this view"),
                    check(
                        key::ONION_SKINS,
                        "Show Onion Skins",
                        "The see-through copies of actors with Onion Skinning on",
                    ),
                    Row::choice(
                        key::REPLICATORS,
                        "Instancers",
                        &ReplicatorDisplay::ALL.map(|m| m.label()),
                        0,
                    )
                    .tip("Which Instancers' copies draw shaded in this view: None draws every copy as a box, Selected shades the selected Instancer's, All shades them all")
                    .not_channel(),
                    check(key::MESHES, "Show Meshes", "Off hides every mesh item in this view"),
                    check(
                        key::TEXTURE_LOCATORS,
                        "Show Texture Locators",
                        "Draw every texture placement gizmo; off, only the selected one and those of the textures picked in the Shader Tree",
                    ),
                    mark_row(
                        key::PIVOTS,
                        "Show Pivots",
                        "Where items show their pivot in this view, the point they turn around. None: only in Pivot mode",
                    ),
                    mark_row(
                        key::CENTERS,
                        "Show Centers",
                        "Where items show their center in this view, the point their position is measured to. None: only in Center mode",
                    ),
                ],
            ),
            Section::new(
                "General Visibility",
                vec![
                    Row::choice(key::WORK_PLANE, "Show Work Plane", &names(&SHOW_WORK_PLANE), 1)
                        .tip("When this view draws the work plane's grid. Active: only while the work plane is on; Always: the automatic plane too; Never")
                        .not_channel(),
                    Row::choice(key::GRID, "Show Grid", &names(&SHOW_GRID), 0)
                        .tip("The ground grid. Inactive Work Plane: hide it while the work plane is on, so only one grid shows")
                        .not_channel(),
                    check(
                        key::FADED_GRID,
                        "Draw Faded Grid",
                        "The grids fade out with distance",
                    ),
                    check(
                        key::GRID_AXES,
                        "Faded Grid Color Axes",
                        "The ground grid's X and Z lines in red and blue; off, or with Draw Faded Grid off, they are grey",
                    ),
                    check(
                        key::BACKDROPS,
                        "Show Backdrop",
                        "Off hides every Backdrop in this view only",
                    ),
                    // BD-77: beside Show Backdrop, greyed while it is off
                    // (BD-76, UIC-92).
                    check(
                        key::BACKDROP_OVERLAY,
                        "Backdrop Overlay",
                        "Backdrops draw on top of the meshes and grid in this view; each Backdrop's Transparency sets how much of the model shows through",
                    )
                    .when(When::Checked(key::BACKDROPS)),
                    check(
                        key::SYMMETRY_PLANE,
                        "Show Symmetry Plane",
                        "With Symmetry on, outline the mirror plane across the active mesh. Off hides only the outline; Symmetry stays on",
                    ),
                    check(
                        key::GROUND_AXES,
                        "Ground X/Z Axes",
                        "The ground grid's X and Z axis lines. They hide with the ground grid",
                    ),
                    check(
                        key::PLANE_BADGE,
                        "Actual Plane Badge",
                        "The marker in the view's corner that shows X, Y and Z and names the plane the work plane is on",
                    ),
                ],
            ),
            Section::new(
                "Selection Visibility",
                vec![
                    check(
                        key::SELECTIONS,
                        "Show Selections",
                        "Off hides every selection highlight in this view",
                    ),
                    check(
                        key::SELECTION_NORMALS,
                        "Show Selection Normals",
                        "A dashed line out of each selected polygon, showing which way it faces",
                    )
                    .when(When::Checked(key::SELECTIONS)),
                    check(
                        key::SELECTED_FILLING,
                        "Show Selected Filling",
                        "The tint on selected polygons",
                    )
                    .when(When::Checked(key::SELECTIONS)),
                    check(
                        key::SELECTED_OUTLINE,
                        "Show Selected Outline",
                        "The outline around selected polygons",
                    )
                    .when(When::Checked(key::SELECTIONS)),
                    check(
                        key::ROLLOVERS,
                        "Show Selection Rollovers",
                        "Off: nothing pre-highlights under the pointer in this view",
                    )
                    .when(When::Checked(key::SELECTIONS)),
                ],
            ),
            performance_section(),
        ],
    )
}

/// Visibility > Performance: what this view may leave out to stay quick.
fn performance_section() -> panel::Section {
    panel::Section::new(
        "Performance",
        vec![
            view_check(
                key::DISPLACEMENTS,
                "Displacements",
                "Off: materials don't move the surface in this view, which keeps heavy scenes quick. Only the Lux style shows displacement",
            ),
            view_check(
                key::SMOOTHING,
                "Mesh Smoothing",
                "Off: every polygon in this view faceted",
            ),
            view_check(
                key::USE_SHADER_TREE,
                "Use Shader Tree",
                "Off: every surface in this view draws in one light grey, without materials or textures (the Lux, Default and Texture styles)",
            ),
            view_check(
                key::USE_TEXTURE,
                "Use Texture",
                "Off: surfaces in this view show their material's own colour without textures (the Lux, Default and Texture styles). Displacement stays",
            ),
        ],
    )
}

/// The Advanced tab: effects and matcap.
fn advanced_tab() -> panel::Tab {
    use panel::{Section, Tab as PanelTab};
    let check = view_check;
    PanelTab::new(
        Tab::Advanced.label(),
        vec![
            Section::new(
                "Effects",
                vec![
                    Row::number(
                        key::AMBIENT_INTENSITY,
                        "Ambient Intensity",
                        Unit::Percent,
                        44.,
                    )
                    .range(0., 200.)
                    .tip("Advanced style: how much light the sides facing away from the light get")
                    .not_channel(),
                    Row::colour(key::AMBIENT_COLOR, "Ambient Color", [1.; 3])
                        .tip("Advanced style: the colour of that light")
                        .not_channel(),
                    check(
                        key::SHADOWS,
                        "Show Shadows",
                        "Advanced style: shadows from the scene's lights (the view light when there are none)",
                    ),
                ],
            ),
            Section::new("Matcap", matcap_rows()),
        ],
    )
}

/// The Active tab: how the active meshes draw.
fn active_tab() -> panel::Tab {
    use panel::{Section, Tab as PanelTab};
    let check = view_check;
    let mut active_shading = shading_rows(true, None);
    // Operandi draws UV boundaries for the whole view, so the row shows
    // once, with the active meshes.
    active_shading.push(check(
        key::UV_SEAMS,
        "Show UV Boundaries",
        "Edges where the selected UV map's islands break (whole view)",
    ));
    // HT-5/HT-6: the header buttons' settings, whole view like the above.
    active_shading.push(check(
        key::WEIGHTS,
        "Show Weightmaps",
        "Colour meshes by the selected weight map (whole view)",
    ));
    active_shading.push(check(
        key::EDGE_WEIGHTS,
        "Show Edge Weights",
        "Colour edges that carry a subdivision weight (whole view)",
    ));
    active_shading.push(check(
        key::DISTORTION,
        "Show UV Distortion",
        "Colour polygons by UV stretch in the selected UV map (whole view)",
    ));
    active_shading.push(check(
        key::CHECKER,
        "Show UV Checker",
        "A check through the selected UV map: stretched UVs show as stretched squares (whole view)",
    ));
    active_shading.extend(checker_image::rows());
    PanelTab::new(
        Tab::Active.label(),
        vec![
            Section::new("Shading", active_shading),
            Section::new(
                "Display",
                vec![
                    Row::choice(
                        key::SHOW_VERTICES,
                        "Show Vertices",
                        &ShowVertices::ALL.map(|m| m.label()),
                        0,
                    )
                    .tip("When the active meshes' points draw in this view; selected points always do")
                    .not_channel(),
                    check(
                        key::INDEPENDENT_POINT_SIZE,
                        "Independent Point Size",
                        "This view draws points at its own size instead of Preferences > Selection's",
                    ),
                    Row::number(key::POINT_SIZE, "Point Size", Unit::Suffix(" px"), 3.)
                        .range(1., 20.)
                        .when(When::Checked(key::INDEPENDENT_POINT_SIZE))
                        .tip("Point dot size in this view")
                        .not_channel(),
                ],
            ),
            Section::new("Transparency Overrides", transparency_rows(true, None)),
            Section::new("Morph Cage", morph_cage::rows()),
        ],
    )
}

/// The Inactive tab: how unselected meshes draw.
fn inactive_tab() -> panel::Tab {
    use panel::{Section, Tab as PanelTab};
    let check = view_check;
    let overrides = When::All(vec![
        When::Unchecked(key::SAME_AS_ACTIVE),
        When::Unchecked(key::INVISIBLE),
    ]);
    PanelTab::new(
        Tab::Inactive.label(),
        vec![
            Section::new(
                "Overrides",
                vec![
                    check(
                        key::SAME_AS_ACTIVE,
                        "Make Inactive Same as Active",
                        "Unselected meshes draw exactly like the active ones (their wire colour too)",
                    ),
                    check(
                        key::INVISIBLE,
                        "Make Inactive Invisible",
                        "Unselected meshes disappear from this view only; they still render and stay in the Item List",
                    ),
                ],
            ),
            Section::new("Shading", shading_rows(false, Some(overrides.clone()))),
            Section::new(
                "Transparency Overrides",
                transparency_rows(false, Some(overrides)),
            ),
        ],
    )
}

/// Every row of `tabs`.
pub(super) fn all_rows(tabs: &[panel::Tab]) -> Vec<Row> {
    tabs.iter()
        .flat_map(|t| t.sections.iter().flat_map(|s| s.rows.iter().cloned()))
        .collect()
}

/// The panel's values from a view's settings (`view`: its type, `None`
/// for Camera).
pub(super) fn panel_values(
    rows: &[Row],
    settings: &view_display::Settings,
    view: Option<View>,
    camera: bool,
) -> Values {
    let mut v = Values::defaults(rows);
    let d = &settings.drawing;
    advanced::values(&mut v, d);
    morph_cage::values(&mut v, &d.morph_cage);
    let kinds = view_kinds(camera);
    v.set(key::VIEW_TYPE, Value::Choice(index_of(&kinds, &view)));
    for (k, on) in [
        (key::CONTROLS, d.controls),
        (key::INFO, d.info),
        (key::ITEM_MODE_WIREFRAME, d.item_mode_wireframe),
        (key::LIGHTS, d.lights),
        (key::CAMERAS, d.cameras),
        (key::MESHES, d.meshes),
        (key::BACKDROPS, d.backdrops),
        (key::BACKDROP_OVERLAY, d.backdrop_overlay),
        (key::SYMMETRY_PLANE, d.symmetry_plane),
        (key::GROUND_AXES, d.ground_axes),
        (key::PLANE_BADGE, d.plane_badge),
        (key::ROLLOVERS, d.rollovers),
        (key::ORBIT_SELECTED, d.orbit_selected),
        (key::INDEPENDENT_POINT_SIZE, d.independent_point_size),
        (key::FADED_GRID, d.faded_grid),
        (key::GRID_AXES, d.grid_axes),
        (key::LOCATORS, d.locators),
        (key::ONION_SKINS, d.onion_skins),
        (key::TEXTURE_LOCATORS, d.texture_locators),
        (key::SCENE_LIGHTING, d.scene_lighting),
        (key::SELECTIONS, d.selections),
        (key::SELECTION_NORMALS, d.selection_normals),
        (key::SELECTED_FILLING, d.selected_filling),
        (key::SELECTED_OUTLINE, d.selected_outline),
        (key::SMOOTHING, d.smoothing),
        (key::DISPLACEMENTS, d.displacements),
        (key::USE_SHADER_TREE, d.use_shader_tree),
        (key::USE_TEXTURE, d.use_texture),
        (key::SHADOWS, d.shadows),
        (key::UV_SEAMS, d.uv_seams),
        (key::WEIGHTS, d.weights),
        (key::DISTORTION, d.distortion),
        (key::CHECKER, d.checker),
        (key::EDGE_WEIGHTS, d.edge_weights),
        (key::SAME_AS_ACTIVE, d.inactive_same_as_active),
        (key::INVISIBLE, d.inactive_invisible),
    ] {
        v.set(k, Value::Bool(on));
    }
    v.set(
        key::BACKGROUND,
        Value::Choice(index_of(&BACKGROUNDS, &d.background)),
    );
    // Never shows whatever the work-plane link was.
    let grid = (d.grid, d.grid_follows_work_plane && d.grid);
    v.set(key::GRID, Value::Choice(index_of(&SHOW_GRID, &grid)));
    v.set(
        key::WORK_PLANE,
        Value::Choice(index_of(&SHOW_WORK_PLANE, &d.work_plane)),
    );
    for (k, show) in [(key::PIVOTS, d.pivots), (key::CENTERS, d.centers)] {
        v.set(k, Value::Choice(index_of(&SHOW_MARKS, &show)));
    }
    v.set(
        key::TRACKBALL,
        Value::Choice(index_of(&TRACKBALL, &d.trackball)),
    );
    let vertices = ShowVertices::ALL
        .iter()
        .position(|&m| m == d.show_vertices)
        .unwrap_or(0);
    v.set(key::SHOW_VERTICES, Value::Choice(vertices));
    let replicators = ReplicatorDisplay::ALL
        .iter()
        .position(|&m| m == d.replicators)
        .unwrap_or(0);
    v.set(key::REPLICATORS, Value::Choice(replicators));
    v.set(
        key::AMBIENT_INTENSITY,
        Value::Number(f64::from(d.ambient_intensity)),
    );
    v.set(key::AMBIENT_COLOR, Value::Colour(linear(d.ambient_color)));
    checker_image::fill(&mut v, d.checker_picture);
    v.set(key::MATCAP, Value::Choice(d.matcap.menu_index()));
    v.set(
        key::MATCAP_IMAGE,
        Value::Text(
            d.matcap
                .path()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        ),
    );
    v.set(key::POINT_SIZE, Value::Number(f64::from(d.point_size)));
    for active in [true, false] {
        let g = if active {
            settings.active
        } else {
            settings.inactive
        };
        let k = |name| key::group(active, name);
        v.set(&k(key::STYLE), Value::Choice(style_index(g.style)));
        v.set(
            &k(key::OVERLAY),
            Value::Choice(index_of(&OVERLAYS, &g.overlay)),
        );
        v.set(&k(key::OPACITY), Value::Number(f64::from(g.opacity)));
        v.set(
            &k(key::WIRE_COLOR),
            Value::Colour(linear(group_wire_color(&g, active))),
        );
        v.set(&k(key::SMOOTH_SHADE), Value::Bool(g.smoothing));
        let t = &g.transparency;
        v.set(
            &k(key::T_MODE),
            Value::Choice(index_of(&TRANSPARENCY_MODES, &t.mode)),
        );
        v.set(&k(key::T_FRONT_COLOR), Value::Colour(linear(t.front_color)));
        v.set(
            &k(key::T_FRONT_OPACITY),
            Value::Number(f64::from(t.front_opacity)),
        );
        v.set(&k(key::T_BACK_COLOR), Value::Colour(linear(t.back_color)));
        v.set(
            &k(key::T_BACK_OPACITY),
            Value::Number(f64::from(t.back_opacity)),
        );
        v.set(&k(key::T_OVERLAY), Value::Bool(t.overlay));
        v.set(&k(key::T_FLAT), Value::Bool(t.flat));
    }
    v
}

/// The colour a group's Wireframe Color row shows: its own, or the theme
/// colour it follows until edited (Wireframe for the active meshes,
/// Inactive Wireframe for the inactive ones).
fn group_wire_color(group: &view_display::Group, active: bool) -> [u8; 3] {
    group.wire_color.unwrap_or_else(|| {
        rgb(if active {
            theme::viewport::wireframe()
        } else {
            theme::viewport::inactive_wireframe()
        })
    })
}

/// Write one changed row back into a view's settings. Returns the new view
/// type when that row changed (`Some(None)`: Camera).
/// The Matcap menu's names (MC-05): the built-in matcaps, then a
/// Library submenu of every matcap under the preset browser's roots
/// (grouped by folder), then Custom Image (any other file).
fn matcap_names() -> Vec<String> {
    matcap_names_in(&crate::matcap::library())
}

pub(super) fn matcap_names_in(library: &crate::matcap::Library) -> Vec<String> {
    let mut names: Vec<String> = crate::matcap::BUILT_IN
        .iter()
        .map(|(_, label, _)| (*label).to_owned())
        .collect();
    let sub = crate::form::SUBMENU;
    for m in library {
        names.push(format!("Library{sub}{}{sub}{}", m.group, m.name));
    }
    names.push("Custom Image".into());
    names
}

/// The Matcap style's matcap rows (an Operandi extra, Jason
/// 2026-11-10): a menu of the built-in and library matcaps (MC-05) and
/// Custom Image, then for Custom Image the file's path and a button to
/// choose one.
fn matcap_rows() -> Vec<Row> {
    let names = matcap_names();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let custom = names.len() - 1;
    vec![
        Row::choice(
            key::MATCAP,
            "Image",
            &names,
            crate::matcap::Choice::default().menu_index(),
        )
            .tip("Matcap style: the matcap the surfaces show (a lit ball, looked up by which way each point faces)")
            .not_channel(),
        Row::text(key::MATCAP_IMAGE, "Custom Image", "")
            .when(When::ChoiceIn(key::MATCAP, vec![custom]))
            .tip("Matcap style: a PNG, JPEG or EXR image of a lit ball to use as the matcap")
            .not_channel(),
        Row::button(key::MATCAP_LOAD, "Load Image…")
            .when(When::ChoiceIn(key::MATCAP, vec![custom]))
            .tip("Choose the matcap image file"),
    ]
}

pub(super) fn apply_value(
    settings: &mut view_display::Settings,
    values: &Values,
    k: &str,
    camera: bool,
) -> Option<Option<View>> {
    let d = &mut settings.drawing;
    advanced::apply(d, values, k);
    morph_cage::apply(&mut d.morph_cage, values, k);
    let flag = |v: &Values| v.bool(k);
    match k {
        key::VIEW_TYPE => {
            return view_kinds(camera)
                .get(values.choice(k))
                .map(|(view, _)| *view);
        }
        key::CONTROLS => d.controls = flag(values),
        key::INFO => d.info = flag(values),
        key::ITEM_MODE_WIREFRAME => d.item_mode_wireframe = flag(values),
        key::LIGHTS => d.lights = flag(values),
        key::CAMERAS => d.cameras = flag(values),
        key::MESHES => d.meshes = flag(values),
        key::BACKDROPS => d.backdrops = flag(values),
        key::BACKDROP_OVERLAY => d.backdrop_overlay = flag(values),
        key::ROLLOVERS => d.rollovers = flag(values),
        key::ORBIT_SELECTED => d.orbit_selected = flag(values),
        key::INDEPENDENT_POINT_SIZE => d.independent_point_size = flag(values),
        key::AMBIENT_INTENSITY => {
            d.ambient_intensity = values.number(k).round().clamp(0., 200.) as u8
        }
        key::AMBIENT_COLOR => d.ambient_color = encoded(values.colour(k)),
        key::POINT_SIZE => d.point_size = values.number(k).clamp(1., 20.) as f32,
        key::FADED_GRID => d.faded_grid = flag(values),
        key::GRID_AXES => d.grid_axes = flag(values),
        key::LOCATORS => d.locators = flag(values),
        key::ONION_SKINS => d.onion_skins = flag(values),
        key::SYMMETRY_PLANE => d.symmetry_plane = flag(values),
        key::GROUND_AXES => d.ground_axes = flag(values),
        key::PLANE_BADGE => d.plane_badge = flag(values),
        key::TEXTURE_LOCATORS => d.texture_locators = flag(values),
        key::SCENE_LIGHTING => d.scene_lighting = flag(values),
        key::SELECTIONS => d.selections = flag(values),
        key::SELECTION_NORMALS => d.selection_normals = flag(values),
        key::SELECTED_FILLING => d.selected_filling = flag(values),
        key::SELECTED_OUTLINE => d.selected_outline = flag(values),
        key::WORK_PLANE => d.work_plane = SHOW_WORK_PLANE[values.choice(k).min(2)].0,
        key::SMOOTHING => d.smoothing = flag(values),
        key::DISPLACEMENTS => d.displacements = flag(values),
        key::USE_SHADER_TREE => d.use_shader_tree = flag(values),
        key::USE_TEXTURE => d.use_texture = flag(values),
        key::PIVOTS => d.pivots = SHOW_MARKS[values.choice(k).min(2)].0,
        key::CENTERS => d.centers = SHOW_MARKS[values.choice(k).min(2)].0,
        key::SHADOWS => d.shadows = flag(values),
        key::UV_SEAMS => d.uv_seams = flag(values),
        key::WEIGHTS => d.weights = flag(values),
        key::DISTORTION => d.distortion = flag(values),
        key::CHECKER => d.checker = flag(values),
        key::EDGE_WEIGHTS => d.edge_weights = flag(values),
        key::SAME_AS_ACTIVE => d.inactive_same_as_active = flag(values),
        key::INVISIBLE => d.inactive_invisible = flag(values),
        key::BACKGROUND => {
            d.background = BACKGROUNDS[values.choice(k).min(BACKGROUNDS.len() - 1)].0;
        }
        key::GRID => {
            let ((grid, follows), _) = SHOW_GRID[values.choice(k).min(2)];
            d.grid = grid;
            d.grid_follows_work_plane = follows;
        }
        key::TRACKBALL => d.trackball = TRACKBALL[values.choice(k).min(2)].0,
        key::SHOW_VERTICES => {
            d.show_vertices = ShowVertices::ALL[values.choice(k).min(ShowVertices::ALL.len() - 1)]
        }
        key::REPLICATORS => {
            d.replicators =
                ReplicatorDisplay::ALL[values.choice(k).min(ReplicatorDisplay::ALL.len() - 1)]
        }
        _ => {
            let (active, name) = match k.split_once('.') {
                Some(("active", name)) => (true, name),
                Some(("inactive", name)) => (false, name),
                _ => return None,
            };
            let g = if active {
                &mut settings.active
            } else {
                &mut settings.inactive
            };
            match name {
                key::STYLE => g.style = Style::ALL[values.choice(k).min(Style::ALL.len() - 1)],
                key::OVERLAY => g.overlay = OVERLAYS[values.choice(k).min(2)].0,
                key::OPACITY => g.opacity = values.number(k).round().clamp(0., 100.) as u8,
                // Once edited the view keeps its own colour (no longer
                // following the theme).
                key::WIRE_COLOR => g.wire_color = Some(encoded(values.colour(k))),
                key::SMOOTH_SHADE => g.smoothing = values.bool(k),
                key::T_MODE => g.transparency.mode = TRANSPARENCY_MODES[values.choice(k).min(2)].0,
                key::T_FRONT_COLOR => g.transparency.front_color = encoded(values.colour(k)),
                key::T_FRONT_OPACITY => {
                    g.transparency.front_opacity = values.number(k).round().clamp(0., 100.) as u8
                }
                key::T_BACK_COLOR => g.transparency.back_color = encoded(values.colour(k)),
                key::T_BACK_OPACITY => {
                    g.transparency.back_opacity = values.number(k).round().clamp(0., 100.) as u8
                }
                key::T_OVERLAY => g.transparency.overlay = values.bool(k),
                key::T_FLAT => g.transparency.flat = values.bool(k),
                _ => {}
            }
        }
    }
    None
}
