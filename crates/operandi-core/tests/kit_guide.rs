//! The guide's kit pages (docs/guide/src/kits/) against the real loader
//! and the example kits, so a sample a reader copies always loads and a
//! tutorial's text never drifts from the kit it builds.
use operandi_core::kit_manifest::{KIT_API_VERSION, KitManifest};
use std::{fs, path::Path, path::PathBuf};

/// Each tutorial page and the example kit it builds.
const TUTORIALS: [(&str, &str); 5] = [
    ("background-tutorial.md", "save_reminder"),
    ("first-kit.md", "key_light"),
    ("item-tutorial.md", "spawn_points"),
    ("mesh-operation-tutorial.md", "mesh_toys"),
    ("python-panel.md", "line_up"),
];

/// Tutorial Python that shows a pattern and isn't part of the kit.
const PATTERN_ONLY: &str = "slow_download()";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The page's fenced blocks of `language`.
fn blocks(page: &str, language: &str) -> Vec<String> {
    let fence = format!("```{language}\n");
    page.split(&fence)
        .skip(1)
        .map(|rest| rest.split("\n```").next().unwrap_or(rest).to_owned())
        .collect()
}

#[test]
fn every_whole_kit_toml_in_the_guide_loads() {
    let mut read = 0;
    for entry in fs::read_dir(repo().join("docs/guide/src/kits")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let page = fs::read_to_string(&path).unwrap();
        for block in blocks(&page, "toml") {
            let table: toml::Table = toml::from_str(&block)
                .unwrap_or_else(|e| panic!("{}: {e}\n{block}", path.display()));
            // Pieces of a kit, and API 4 kits (another loader), stay out.
            let whole = table.get("kit").is_some_and(|k| k.get("id").is_some());
            let api = table.get("kit").and_then(|k| k.get("api_version"));
            if !whole || api.and_then(toml::Value::as_integer) > Some(KIT_API_VERSION.into()) {
                continue;
            }
            KitManifest::parse(&block)
                .unwrap_or_else(|e| panic!("{}: {e}\n{block}", path.display()));
            read += 1;
        }
    }
    assert!(read >= TUTORIALS.len(), "only {read} kits found");
}

#[test]
fn the_tutorials_show_their_example_kits_word_for_word() {
    for (page, id) in TUTORIALS {
        let text = fs::read_to_string(repo().join("docs/guide/src/kits").join(page)).unwrap();
        let kit = repo().join("examples/kits").join(id);
        let manifest = fs::read_to_string(kit.join("kit.toml")).unwrap();
        KitManifest::parse(&manifest).unwrap_or_else(|e| panic!("{id}: {e}"));
        let shown = blocks(&text, "toml");
        assert!(!shown.is_empty(), "{page} shows no kit.toml");
        for block in shown {
            assert!(
                manifest.contains(&block),
                "{page} differs from {id}:\n{block}"
            );
        }
        let module = kit.join("python").join(id).join("__init__.py");
        let code = fs::read_to_string(module).unwrap_or_default();
        for block in blocks(&text, "python") {
            assert!(
                block.contains(PATTERN_ONLY) || code.contains(&block),
                "{page} differs from {id}:\n{block}"
            );
        }
    }
}
