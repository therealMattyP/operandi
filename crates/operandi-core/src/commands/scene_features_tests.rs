//! The list of new saved features: reading its files, numbering them in
//! landing order, and what saving and opening make of it.

use super::*;

/// The build script's side, compiled again here so it can be tested.
mod list {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/build_scene_features.rs"
    ));

    /// The names and versions of features with these files and numbers.
    fn numbered(files: &[&str], numbers: &str) -> Vec<(u32, String)> {
        let features = files
            .iter()
            .map(|name| parse_feature(name, "check: crate::a::has_it\nholds: it").unwrap())
            .collect();
        number_features(features, &parse_numbers(numbers).unwrap())
            .into_iter()
            .map(|(version, f)| (version, f.name))
            .collect()
    }

    fn pairs(expected: &[(u32, &str)]) -> Vec<(u32, String)> {
        expected.iter().map(|&(v, n)| (v, n.to_owned())).collect()
    }

    #[test]
    fn landed_features_keep_their_numbers_and_new_ones_count_on() {
        // `apple` sorts first but landed last; `cherry` hasn't landed.
        let numbers = "# comment\n204 banana\n205 apple\n";
        assert_eq!(
            numbered(&["cherry", "apple", "banana"], numbers),
            pairs(&[(204, "banana"), (205, "apple"), (206, "cherry")])
        );
        assert_eq!(
            numbered(&["zebra", "ant"], ""),
            pairs(&[(204, "ant"), (205, "zebra")])
        );
    }

    #[test]
    fn a_backed_out_features_number_is_never_given_again() {
        let numbers = "204 gone\n205 gone_too\n";
        assert_eq!(numbered(&["fresh"], numbers), pairs(&[(206, "fresh")]));
        // It keeps its number if it comes back.
        assert_eq!(
            numbered(&["fresh", "gone"], numbers),
            pairs(&[(204, "gone"), (206, "fresh")])
        );
    }

    #[test]
    fn a_spoiled_number_list_is_refused() {
        for bad in [
            "204 a\n204 b\n",
            "205 a\n204 b\n",
            "203 a\n",
            "193 a\n",
            "204 a\n205 a\n",
            "204\n",
            "a 204\n",
            "204 Bad Name\n",
            "<<<<<<< HEAD\n204 a\n",
        ] {
            assert!(parse_numbers(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn a_feature_file_needs_a_name_a_check_and_what_it_holds() {
        let good = "# note\ncheck: crate::a::has_it\nholds: a thing: with a colon\n";
        assert_eq!(
            parse_feature("flow_force", good).unwrap(),
            FeatureFile {
                name: "flow_force".into(),
                check: "crate::a::has_it".into(),
                holds: "a thing: with a colon".into(),
            }
        );
        assert!(parse_feature("Flow-Force", good).is_err());
        for bad in [
            "",
            "check: crate::a::has_it",
            "holds: it",
            "check: has_it\nholds: it",
            "check: crate::a::has_it()\nholds: it",
            "check: crate::a::b\ncheck: crate::a::c\nholds: it",
            "check: crate::a::b\nholds: it\nversion: 204",
        ] {
            assert!(parse_feature("x", bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn the_rust_names_each_version_and_lists_them_oldest_first() {
        let features = ["b", "a"]
            .map(|n| parse_feature(n, "check: crate::m::has\nholds: \"it\"").unwrap())
            .into();
        let numbers = parse_numbers("204 b").unwrap();
        let rust = features_as_rust(&number_features(features, &numbers));
        assert!(rust.contains("pub const B: u32 = 204;"), "{rust}");
        assert!(rust.contains("pub const A: u32 = 205;"), "{rust}");
        assert!(rust.contains(r#"holds: "\"it\"", check: crate::m::has"#));
        assert!(rust.find("version: 204") < rust.find("version: 205"));
    }

    #[test]
    fn this_checkouts_list_reads() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scene-features");
        let numbered = read_scene_features(&dir).unwrap();
        for (version, feature) in &numbered {
            assert_eq!(super::version_of(&feature.name), Some(*version));
        }
        assert_eq!(numbered.len(), super::FEATURES.len());
    }

    /// How many versions `persistence.rs` names. The set is closed.
    const FIXED_VERSIONS: usize = 183;

    /// A pull request written before the list, or by habit, would claim a
    /// number in `persistence.rs` that another feature has or gets.
    #[test]
    fn no_new_version_numbers_in_persistence() {
        let source = include_str!("persistence.rs");
        let mut seen = std::collections::BTreeMap::new();
        let advice = "don't pick a number, add a file to \
                      crates/operandi-core/scene-features (see its README.md)";
        for line in source.lines() {
            let Some((name, value)) = line.split_once("_VERSION: u32 = ") else {
                continue;
            };
            let Some(Ok(number)) = value.strip_suffix(';').map(str::parse::<u32>) else {
                continue;
            };
            let free = number <= LAST_FIXED_VERSION && ![193, 194].contains(&number);
            assert!(free, "{name}_VERSION = {number}: {advice}");
            if let Some(other) = seen.insert(number, name) {
                panic!("{name}_VERSION and {other}_VERSION are both {number}: {advice}");
            }
        }
        assert_eq!(seen.len(), FIXED_VERSIONS, "{advice}");
    }
}

/// Two made-up features: a high next id, and any item.
const SAMPLE: &[Feature] = &[
    Feature {
        name: "high_id",
        version: 204,
        holds: "a high id",
        check: |s| s.next_id > 1_000,
    },
    Feature {
        name: "items",
        version: 206,
        holds: "an item",
        check: |s| !s.items.is_empty(),
    },
];

fn high_id_scene() -> Scene {
    let mut scene = Scene::default();
    scene.items.clear();
    scene.next_id = 5_000;
    scene
}

#[test]
fn a_scene_needs_the_newest_feature_it_uses_and_no_newer() {
    let mut scene = high_id_scene();
    assert_eq!(newest_used(SAMPLE, &scene).unwrap().name, "high_id");
    scene.new_mesh().unwrap();
    assert_eq!(newest_used(SAMPLE, &scene).unwrap().name, "items");
    scene.items.clear();
    scene.next_id = 1;
    assert!(newest_used(SAMPLE, &scene).is_none());
}

#[test]
fn a_file_that_claims_too_low_a_version_is_refused() {
    let scene = high_id_scene();
    let refusal = refuse_undeclared(SAMPLE, &scene, 203).unwrap_err();
    assert_eq!(
        refusal,
        "This scene holds a high id, which requires native version 204"
    );
    // A newer feature the scene doesn't use is no reason to refuse it.
    for version in [204, 205, 206] {
        assert_eq!(refuse_undeclared(SAMPLE, &scene, version), Ok(()));
    }
}

/// Saving and autosave run every check; one that opens packed meshes would
/// unpack a huge scene each time.
#[test]
fn no_check_opens_a_packed_mesh() {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    // A 64 × 32 sphere, 2,048 polygons: past `PACK_MIN_POLYGONS`.
    let sphere = crate::radial::RadialParameters {
        radius: glam::DVec3::ONE,
        sides: 64,
        segments: 32,
    };
    let mesh = crate::radial::globe_geometry(glam::DVec3::ZERO, sphere).unwrap();
    let item = scene.items.last_mut().unwrap();
    item.mesh = mesh.into();
    assert!(item.mesh.pack());
    for feature in FEATURES {
        let opens = crate::mesh_slot::read_opens();
        (feature.check)(&scene);
        assert_eq!(
            crate::mesh_slot::read_opens(),
            opens,
            "{}: read the mesh with read_attributes(), polygon_count() or read()",
            feature.name
        );
    }
}
