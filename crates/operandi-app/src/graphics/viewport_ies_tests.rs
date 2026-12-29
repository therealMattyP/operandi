//! Photometric light profiles in the Advanced viewport (viewport_ies.rs).
use super::viewport_ies::{IesTable, append_tables, rows_needed};
use super::viewport_lighting::{Light, lights};
use crate::view::advanced_view::Lighting;
use glam::{DVec3, Vec3};
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::photometry::Photometry;
use operandi_core::{Scene, Transform};

const DOWNLIGHT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/photometry/operandi-downlight.ies"
);

/// A made-up fixture that differs by horizontal angle: brighter toward
/// local X (0°) than toward local Y (90°), mirrored into four quadrants.
const QUADRANTS: &str = "IESNA:LM-63-2002
TILT=NONE
1 1000 1 3 2 1 2 0 0 0
1 1 100
0 90 180
0 90
1000 600 0
1000 200 0
";

/// The table's value at grid sample (`v`, `h`).
fn entry(table: &IesTable, v: usize, h: usize) -> f32 {
    let k = h * table.rows[0][0] as usize + v;
    table.rows[1 + k / 4][k % 4]
}

fn photometric(file: &str, cone_angle: f64, rotation: DVec3) -> (Scene, LightSettings) {
    let light = LightSettings {
        photometry_file: file.to_string(),
        cone_angle,
        ..LightSettings::new(LightKind::Photometric)
    };
    let mut scene = Scene::default();
    scene
        .add_light(
            light.clone(),
            Transform {
                translation: DVec3::new(0., 2., 0.),
                rotation,
                ..Default::default()
            },
        )
        .unwrap();
    (scene, light)
}

fn scene_lights(scene: &Scene) -> Vec<Light> {
    lights(scene, Some(Lighting::Scene), false, Vec3::Y)
}

#[test]
fn a_round_file_is_one_column_divided_by_its_peak() {
    let file = Photometry::load(std::path::Path::new(DOWNLIGHT)).unwrap();
    let table = IesTable::new(&file).unwrap();
    assert_eq!(table.rows[0][..2], [181., 1.]);
    assert_eq!(table.rows.len(), 1 + 181usize.div_ceil(4));
    let peak = file.peak_candela();
    for v in [0, 10, 45, 67, 90, 135, 180] {
        let want = (file.sample(v as f64, 0.) / peak) as f32;
        assert!((entry(&table, v, 0) - want).abs() < 1e-6, "{v}°");
    }
    assert_eq!(entry(&table, 0, 0), 1.);
}

#[test]
fn a_file_that_varies_round_the_axis_gets_columns_every_five_degrees() {
    let file = Photometry::parse(QUADRANTS).unwrap();
    let table = IesTable::new(&file).unwrap();
    assert_eq!(table.rows[0][..2], [181., 72.]);
    // 90° down the side: 0.6 toward X (0°, 180°), 0.2 toward Y (90°, 270°).
    for (h, want) in [(0, 0.6), (18, 0.2), (36, 0.6), (54, 0.2)] {
        assert!((entry(&table, 90, h) - want).abs() < 1e-6, "column {h}");
    }
    assert!(entry(&table, 90, 9) > 0.2 && entry(&table, 90, 9) < 0.6);
}

#[test]
fn a_file_with_no_light_makes_no_table() {
    let dark = QUADRANTS.replace("1000 600 0\n1000 200 0", "0 0 0\n0 0 0");
    assert!(IesTable::new(&Photometry::parse(&dark).unwrap()).is_none());
}

#[test]
fn a_photometric_light_carries_its_table_and_horizontal_axis() {
    // Turned a quarter round its own axis: local X now points along world Y.
    let (scene, _) = photometric(
        DOWNLIGHT,
        std::f64::consts::TAU,
        DVec3::new(0., 0., std::f64::consts::FRAC_PI_2),
    );
    let light = &scene_lights(&scene)[0];
    assert!(light.profile.is_some());
    assert_eq!(light.rows[0][3], 1., "a cone of 360° is a point light");
    let across = Vec3::from_slice(&light.rows[4][..3]);
    assert!(across.abs_diff_eq(Vec3::Y, 1e-6), "{across}");
    assert!(across.dot(light.facing()).abs() < 1e-6);
}

#[test]
fn a_photometric_cone_under_half_a_turn_limits_it_like_a_spot() {
    let (scene, light) = photometric(DOWNLIGHT, 1.2, DVec3::ZERO);
    let shown = &scene_lights(&scene)[0];
    assert_eq!(shown.rows[0][3], 2.);
    assert_eq!(shown.rows[2][3], (light.cone_angle * 0.5).cos() as f32);
    assert!(shown.profile.is_some());
}

#[test]
fn a_photometric_light_without_a_readable_file_is_a_plain_point() {
    for file in ["", "/no/such/file.ies"] {
        let (scene, _) = photometric(file, std::f64::consts::TAU, DVec3::ZERO);
        let light = &scene_lights(&scene)[0];
        assert!(light.profile.is_none(), "{file:?}");
        assert_eq!(light.rows[4], [0.; 4]);
    }
}

#[test]
fn lights_sharing_a_file_share_one_table_after_the_records() {
    let (mut scene, light) = photometric(DOWNLIGHT, std::f64::consts::TAU, DVec3::ZERO);
    scene.add_light(light, Transform::default()).unwrap();
    scene
        .add_light(LightSettings::new(LightKind::Point), Transform::default())
        .unwrap();
    let shown = scene_lights(&scene);
    assert_eq!(shown.len(), 3);
    let table_rows = shown[0].profile.as_ref().unwrap().rows.len();
    assert_eq!(rows_needed(&shown), table_rows);
    let mut packet = vec![[3., 0., 0., 0.]];
    packet.extend(shown.iter().flat_map(|l| l.rows));
    let records = packet.len();
    append_tables(&mut packet, &shown);
    assert_eq!(packet.len(), records + table_rows);
    let offsets: Vec<f32> = (0..3).map(|j| packet[1 + 6 * j + 4][3]).collect();
    assert_eq!(offsets, [records as f32, records as f32, 0.]);
    assert_eq!(packet[records][..2], [181., 1.]);
}

#[test]
fn reading_the_file_again_builds_a_new_table() {
    let path = std::env::temp_dir().join(format!("operandi-ies-reload-{}.ies", std::process::id()));
    std::fs::write(&path, QUADRANTS).unwrap();
    let path = path.to_str().unwrap().to_string();
    let first = super::viewport_ies::table(&path).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &first,
        &super::viewport_ies::table(&path).unwrap()
    ));
    std::fs::write(&path, QUADRANTS.replace("1000 200 0", "1000 400 0")).unwrap();
    crate::light_tier2_ui::forget_photometry(&path);
    let second = super::viewport_ies::table(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!((entry(&second, 90, 18) - 0.4).abs() < 1e-6);
    assert_ne!(first, second);
}

/// #2683: loading a changed file again by command shows the new pattern, as
/// Browse... does.
#[test]
fn loading_a_file_again_by_command_reads_it_again() {
    let path =
        std::env::temp_dir().join(format!("operandi-ies-command-{}.ies", std::process::id()));
    let shown = path.to_string_lossy().into_owned();
    let mut a = crate::tests::box_app();
    a.execute("item.create light.photometric");
    let item = a.editor.scene.active().unwrap().id;
    let line = format!("light.photometryFile filename:{{{shown}}} item:{item}");
    let file = |edge: u32| {
        format!(
            "IESNA:LM-63-2002\nTILT=NONE\n1 1000 1 2 1 1 2 0 0 0\n1 1 1\n0 90\n0\n1000 {edge}\n"
        )
    };
    std::fs::write(&path, file(500)).unwrap();
    a.execute(&line);
    let first = super::viewport_ies::table(&shown).expect("the first file reads");
    std::fs::write(&path, file(0)).unwrap();
    a.execute(&line);
    let second = super::viewport_ies::table(&shown).expect("the second file reads");
    std::fs::remove_file(&path).ok();
    assert!(first.rows != second.rows, "{}", a.status);
}

/// Browse... and the command leave the same scene.
#[test]
fn a_chosen_file_loads_like_the_command() {
    let mut a = crate::tests::box_app();
    a.execute("item.create light.photometric");
    let item = a.editor.scene.active().unwrap().id;
    let mut typed = a.editor.clone();
    let file = std::path::absolute(DOWNLIGHT).unwrap();
    a.photometry_chosen(item, file.clone());
    assert_eq!(a.status, "Photometry file loaded");
    let line = format!(
        "light.photometryFile filename:{{{}}} item:{item}",
        file.display()
    );
    operandi_core::command_line::run_line(&mut typed, &line)
        .unwrap()
        .unwrap();
    assert_eq!(a.editor.scene, typed.scene);
}

#[test]
fn ies_angles_point_where_cycles_reads_them() {
    use crate::light_tier2_ui::ies_direction;
    // Cycles (svm_node_ies): v = acos(−z), h = atan2(x, y) + 180°.
    for (v, h) in [
        (0., 0.),
        (30., 0.),
        (90., 90.),
        (60., 180.),
        (120., 270.),
        (45., 300.),
    ] {
        let d = ies_direction(v, h);
        assert!((d.length() - 1.).abs() < 1e-12);
        assert!(((-d.z).acos().to_degrees() - v).abs() < 1e-9, "{v} {h}");
        if v > 0. {
            let back = (d.x.atan2(d.y).to_degrees() + 180.).rem_euclid(360.);
            assert!(
                (back - h).abs() < 1e-9 || (back - h).abs() > 359.9,
                "{v} {h} {back}"
            );
        }
    }
    assert!(ies_direction(90., 0.).abs_diff_eq(-DVec3::Y, 1e-12));
    assert!(ies_direction(90., 90.).abs_diff_eq(-DVec3::X, 1e-12));
    assert!(ies_direction(90., 270.).abs_diff_eq(DVec3::X, 1e-12));
}

#[test]
fn the_viewport_web_reaches_furthest_where_the_file_is_brightest() {
    // Brightest sideways at 270°: the web's widest ring point is along +X.
    let text = "IESNA:LM-63-2002
TILT=NONE
1 1000 1 3 5 1 2 0 0 0
1 1 100
0 90 180
0 90 180 270 360
100 300 0
100 100 0
100 300 0
100 900 0
100 300 0
";
    let path = std::env::temp_dir().join(format!("operandi-ies-web-{}.ies", std::process::id()));
    std::fs::write(&path, text).unwrap();
    let light = LightSettings {
        photometry_file: path.to_str().unwrap().to_string(),
        ..LightSettings::new(LightKind::Photometric)
    };
    let marks = crate::light_tier2_ui::photometric_marks(glam::DMat4::IDENTITY, &light);
    std::fs::remove_file(&path).unwrap();
    let far = marks
        .iter()
        .filter_map(|m| match m {
            crate::camera_light_ui::Mark::Line([p, _]) => Some(*p),
            _ => None,
        })
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap();
    assert!(far.normalize().abs_diff_eq(DVec3::X, 1e-6), "{far}");
}
