//! The Folders layout (Jason 2026-12-20): the layout command and its
//! saving, the folder tiles, going up and down, and the drawn frame.
use super::*;

fn app() -> Operandi {
    let mut a = Operandi::empty();
    a.initialize_new_document();
    a.load_preset_browser();
    a
}

/// A root "Lib" holding Woods/Oak (with a picture) and Stones, plus a
/// picture at the top. Returns the root.
fn library(a: &mut Operandi) -> PathBuf {
    let lib = a.environment.paths().data_root().join("Lib");
    std::fs::create_dir_all(lib.join("Woods/Oak")).unwrap();
    std::fs::create_dir_all(lib.join("Stones")).unwrap();
    for file in ["Woods/Oak/oak_bark.png", "Woods/pine.png", "slate.png"] {
        image::RgbImage::from_pixel(2, 2, image::Rgb([1, 2, 3]))
            .save(lib.join(file))
            .unwrap();
    }
    a.preset_browser.add_root(lib.clone(), None);
    a.preset_browser.show_folder(lib.clone());
    listed(a);
    lib
}

/// Wait for the background listing of the shown folder.
fn listed(a: &mut Operandi) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut t = 0.;
    while a.preset_browser.listing_busy() || a.preset_browser.listing.is_none() {
        t += 2.;
        a.preset_browser.tick(t);
        assert!(
            std::time::Instant::now() < deadline,
            "listing never arrived"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Every bit of text one frame of the browser body drew.
fn frame_text(a: &mut Operandi) -> String {
    fn walk(shape: &egui::Shape, out: &mut String) {
        match shape {
            egui::Shape::Text(t) => {
                out.push_str(&t.galley.job.text);
                out.push('\n');
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let ctx = Context::default();
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 600.))),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        CentralPanel::default().show(ctx, |ui| a.preset_browser_body(ui, false));
    });
    let mut out = String::new();
    for clipped in &output.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn tiles(a: &mut Operandi) -> Vec<(String, bool)> {
    a.preset_browser
        .folder_tiles()
        .into_iter()
        .map(|t| (crate::preset_browser::folder_name(&t.path), t.parent))
        .collect()
}

#[test]
fn the_layout_command_takes_names_numbers_query_and_bare_toggle() {
    let mut a = app();
    assert_eq!(a.preset_browser.layout, BrowserLayout::Tree, "default");
    for (given, want) in [
        ("folders", BrowserLayout::Folders),
        ("0", BrowserLayout::Tree),
        ("1", BrowserLayout::Folders),
        ("Tree", BrowserLayout::Tree),
    ] {
        a.execute(&format!("operandi.pbview.layout layout:{given}"));
        assert_eq!(a.preset_browser.layout, want, "{given}");
    }
    a.execute("operandi.pbview.layout");
    assert_eq!(
        a.preset_browser.layout,
        BrowserLayout::Folders,
        "bare toggles"
    );
    a.execute("operandi.pbview.layout layout:?");
    assert_eq!(a.status, "folders");
    assert_eq!(
        a.preset_browser.layout,
        BrowserLayout::Folders,
        "a query changes nothing"
    );
    a.execute("operandi.pbview.layout layout:grid");
    assert_eq!(a.preset_browser.layout, BrowserLayout::Folders);
}

#[test]
fn the_layout_is_saved_and_old_files_open_in_the_tree() {
    let mut a = app();
    a.execute("operandi.pbview.layout layout:folders");
    a.save_preset_browser();
    let mut b = Operandi::with_environment(a.environment.clone());
    b.load_preset_browser();
    assert_eq!(b.preset_browser.layout, BrowserLayout::Folders);
    // A preset-browser.json written before the layout existed.
    let old: BrowserLayout = serde_json::from_str("\"tree\"").unwrap();
    assert_eq!(old, BrowserLayout::Tree);
    assert_eq!(
        serde_json::to_string(&BrowserLayout::Folders).unwrap(),
        "\"folders\""
    );
}

#[test]
fn folder_tiles_come_only_in_the_folders_layout_with_parent_below_a_root() {
    let mut a = app();
    let lib = library(&mut a);
    assert!(tiles(&mut a).is_empty(), "the tree layout has no tiles");
    a.execute("operandi.pbview.layout layout:folders");
    let at_root = tiles(&mut a);
    assert!(
        at_root.iter().all(|(_, parent)| !parent),
        "no (parent) at a root: {at_root:?}"
    );
    let mut names: Vec<&str> = at_root.iter().map(|(n, _)| n.as_str()).collect();
    names.sort();
    assert_eq!(names, ["Stones", "Woods"]);
    a.preset_browser.open_folder_tile(lib.join("Woods"));
    listed(&mut a);
    assert_eq!(
        tiles(&mut a),
        [("Lib".to_owned(), true), ("Oak".to_owned(), false)],
        "(parent) first, then the subfolders"
    );
    // The files of the folder are still the entries.
    let shown: Vec<String> = a
        .preset_browser
        .shown()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(shown, ["pine"]);
    // A search shows its results without the folders.
    a.execute("pbview.filterString filter:oak");
    assert!(tiles(&mut a).is_empty());
}

#[test]
fn going_up_highlights_the_folder_you_came_from_and_the_chain_follows() {
    let mut a = app();
    let lib = library(&mut a);
    a.execute("operandi.pbview.layout layout:folders");
    a.preset_browser.open_folder_tile(lib.join("Woods"));
    a.preset_browser.open_folder_tile(lib.join("Woods/Oak"));
    assert_eq!(
        a.preset_browser.folder_chain(),
        [lib.clone(), lib.join("Woods"), lib.join("Woods/Oak")]
    );
    a.preset_browser.open_folder_tile(lib.join("Woods"));
    assert_eq!(a.preset_browser.folder.as_ref(), Some(&lib.join("Woods")));
    assert_eq!(
        a.preset_browser.highlight.as_ref(),
        Some(&lib.join("Woods/Oak"))
    );
    assert_eq!(a.preset_browser.root_of(&lib.join("Woods/Oak")), Some(lib));
}

#[test]
fn the_folders_layout_draws_tiles_and_no_tree_in_every_view() {
    let mut a = app();
    let lib = library(&mut a);
    a.execute("operandi.pbview.layout layout:folders");
    a.preset_browser.open_folder_tile(lib.join("Woods"));
    listed(&mut a);
    for view in ["vertical", "horizontal", "list"] {
        a.execute(&format!("pbview.mode mode:{view}"));
        let text = frame_text(&mut a);
        for want in ["(parent)", "Oak", "pine"] {
            assert!(text.contains(want), "{view}: {want} missing in\n{text}");
        }
        // No tree: its "(add path…)" row isn't drawn (it lives in the
        // path drop-down, closed here).
        assert!(!text.contains("(add path…)"), "{view}: tree drawn");
    }
    // In the tile views the folder tiles are the drop targets (PB-120).
    a.execute("pbview.mode mode:vertical");
    let _ = frame_text(&mut a);
    let targets: Vec<&PathBuf> = a
        .preset_browser
        .folder_rects
        .iter()
        .map(|(p, _)| p)
        .collect();
    assert!(targets.contains(&&lib), "(parent) goes to Lib: {targets:?}");
    assert!(targets.contains(&&lib.join("Woods/Oak")), "{targets:?}");
    // Back to the tree: it's drawn again.
    a.execute("operandi.pbview.layout layout:tree");
    let text = frame_text(&mut a);
    assert!(text.contains("(add path…)"));
    assert!(!text.contains("(parent)"));
}

#[test]
fn an_empty_subfolder_still_offers_the_way_back_up() {
    let mut a = app();
    let lib = library(&mut a);
    a.execute("operandi.pbview.layout layout:folders");
    a.preset_browser.open_folder_tile(lib.join("Stones"));
    listed(&mut a);
    let text = frame_text(&mut a);
    assert!(text.contains("(parent)"), "{text}");
    assert!(text.contains("holds nothing"), "{text}");
}

#[test]
fn a_zone_swaps_in_its_own_layout_and_old_files_start_zones_on_folder_tiles() {
    let mut a = app();
    assert_eq!(a.preset_browser.zone_layout, BrowserLayout::Folders);
    a.preset_browser.set_in_zone(true);
    assert_eq!(a.preset_browser.layout, BrowserLayout::Folders);
    a.preset_browser.set_layout(BrowserLayout::Tree);
    a.preset_browser.set_in_zone(true);
    assert_eq!(
        a.preset_browser.layout,
        BrowserLayout::Tree,
        "no double swap"
    );
    a.preset_browser.set_in_zone(false);
    assert_eq!(a.preset_browser.layout, BrowserLayout::Tree);
    assert_eq!(a.preset_browser.zone_layout, BrowserLayout::Tree);
    // A preset-browser.json from before the zone layout: zones get tiles.
    let path = a.environment.paths().data_root().join("old-browser.json");
    std::fs::write(&path, r#"{"version":1,"layout":"tree"}"#).unwrap();
    let b = crate::preset_browser::PresetBrowser::load(
        &path,
        a.environment.paths().data_root().join("Presets"),
        a.environment.paths().data_root().join("cache"),
    );
    assert_eq!(b.layout, BrowserLayout::Tree);
    assert_eq!(b.zone_layout, BrowserLayout::Folders);
}
