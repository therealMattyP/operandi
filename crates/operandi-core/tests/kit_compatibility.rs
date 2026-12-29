//! Exercise the unchanged examples and bundled kit through the shipped loaders.
use operandi_core::command_line;
use operandi_core::kit_folder::{self, FoundKit, KitState};
use operandi_core::kit_manifest::MANIFEST_FILE;
use operandi_core::render_snapshot::{
    self, Camera, F32s, IDENTITY, Mesh, RenderSection, Snapshot, U32s,
};
use operandi_core::{Command, Editor, kit_commands, kit_import, kit_render};
use std::{fs, path::Path};

const EXAMPLES: [(&str, u32); 5] = [
    ("command_macro", 2),
    ("off_import", 1),
    ("procedural_volume", 2),
    ("snapshot_preview", 3),
    ("tri_import", 2),
];

#[test]
fn kit_compatibility_loads_api_1_2_and_3_examples_and_bundled_hydra() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let examples = repo.join("examples/kits");
    let root = render_snapshot::scratch_folder("kit-compatibility").unwrap();
    let installed = root.join("Kits");
    for (id, _) in EXAMPLES {
        let source = examples.join(id);
        assert_eq!(kit_folder::install(&source, &installed, false).unwrap(), id);
        assert_eq!(
            fs::read(source.join(MANIFEST_FILE)).unwrap(),
            fs::read(installed.join(id).join(MANIFEST_FILE)).unwrap()
        );
    }
    let found = kit_folder::discover_all(&installed, Some(&repo.join("kits")));
    let mut state = KitState::default();
    for (id, version) in EXAMPLES.into_iter().chain([("hydra", 3)]) {
        let kit = found.iter().find(|kit| kit.id() == id).unwrap();
        assert_eq!(kit.manifest.as_ref().unwrap().kit.api_version, version);
        if id == "hydra" {
            assert!(kit.bundled && state.is_on(kit));
        } else {
            assert!(state.set_on(kit, true));
        }
    }
    check_macro(&found, &state);
    check_imports(&found, &state, &examples);
    check_renderers(&found, &state, &root);
    fs::remove_dir_all(root).unwrap();
}

fn check_macro(found: &[FoundKit], state: &KitState) {
    let _turn = super::kit_commands::INTERNING
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let commands = kit_commands::load(found, state);
    assert!(commands.problems.is_empty(), "{:?}", commands.problems);
    let mut editor = Editor::default();
    kit_commands::set_kit_commands(&mut editor, commands.commands);
    command_line::run_line(&mut editor, "command_macro.pair")
        .expect("macro in the registry")
        .unwrap();
    assert!(editor.scene.items.iter().any(|item| item.name == "Left"));
    assert!(editor.scene.items.iter().any(|item| item.name == "Right"));
    assert_eq!(editor.history.undo.len(), 1);
    let kit = found
        .iter()
        .find(|kit| kit.id() == "command_macro")
        .unwrap();
    assert_eq!(kit.manifest.as_ref().unwrap().panels[0].id, "pair");
}

fn check_imports(found: &[FoundKit], state: &KitState, examples: &Path) {
    let imports = kit_import::load(found, state);
    if let Some(off) = imports
        .importers
        .iter()
        .find(|importer| importer.kit_id == "off_import")
    {
        let data = kit_import::run(off, &examples.join("off_import/cube.off")).unwrap();
        assert_eq!(data.scene.items[0].mesh.vertices.len(), 8);
        assert_eq!(data.scene.items[0].mesh.faces.len(), 6);
        let mut editor = Editor::default();
        command_line::run_line(&mut editor, "mesh.new name:Existing")
            .unwrap()
            .unwrap();
        let selection = editor.scene.selection.clone();
        let item_count = editor.scene.items.len();
        editor
            .dispatch(Command::ImportScene {
                scene: Box::new(data.scene),
            })
            .unwrap();
        assert_eq!(editor.scene.items.len(), item_count + 1);
        assert_eq!(editor.scene.selection, selection);
    } else {
        assert!(
            imports
                .problems
                .iter()
                .any(|problem| problem.starts_with("Kit off_import:"))
        );
        assert!(
            std::env::var_os("OPERANDI_REQUIRE_KIT_EXAMPLE_HELPERS").is_none(),
            "build the OFF helper before the release compatibility run"
        );
    }
    let tutorial = imports
        .importers
        .iter()
        .find(|importer| importer.kit_id == "tri_import")
        .unwrap();
    assert_eq!(tutorial.extensions, ["tri"]);
}

fn check_renderers(found: &[FoundKit], state: &KitState, root: &Path) {
    let renderers = kit_render::load(found, state, &root.join("renderer-cache"));
    let hydra = renderers
        .renderers
        .iter()
        .find(|renderer| renderer.id == "hydra.storm")
        .unwrap();
    assert!(hydra.live);
    if hydra.helper.is_some() {
        assert!(
            !renderers
                .problems
                .iter()
                .any(|problem| problem.starts_with("Kit hydra:")),
            "{:?}",
            renderers.problems
        );
    }
    let preview = renderers
        .renderers
        .iter()
        .find(|renderer| renderer.id == "snapshot_preview.preview")
        .unwrap();
    assert_eq!(preview.outputs, ["combined", "depth", "normal"]);
    if preview.runnable() {
        render_preview(preview, root);
    } else {
        assert!(
            renderers
                .problems
                .iter()
                .any(|problem| problem.starts_with("Kit snapshot_preview:"))
                || preview.helper.is_none()
        );
        assert!(
            std::env::var_os("OPERANDI_REQUIRE_KIT_EXAMPLE_HELPERS").is_none(),
            "build the snapshot preview helper before the release compatibility run"
        );
    }
}

fn render_preview(preview: &kit_render::KitRenderer, root: &Path) {
    const SIDE: u32 = 8;
    let snapshot_folder = root.join("snapshot");
    let output = root.join("output");
    let snapshot = Snapshot {
        render: RenderSection {
            width: SIDE,
            height: SIDE,
            outputs: preview.outputs.clone(),
            ..Default::default()
        },
        camera: Camera {
            transform: IDENTITY,
            projection: "perspective".into(),
            fov_degrees: Some(45.0),
            ..Default::default()
        },
        meshes: vec![Mesh {
            id: 1,
            name: "Triangle".into(),
            positions: F32s(vec![
                [-1.0, -1.0, -2.0],
                [1.0, -1.0, -2.0],
                [0.0, 1.0, -2.0],
            ]),
            triangles: U32s(vec![[0, 1, 2]]),
            transform: IDENTITY,
            ..Default::default()
        }],
        ..Default::default()
    };
    render_snapshot::write(&snapshot, &snapshot_folder).unwrap();
    fs::create_dir(&output).unwrap();
    kit_render::run_frame(
        preview,
        &snapshot_folder,
        &output,
        1,
        &preview.outputs,
        &|| false,
        &mut |_| {},
    )
    .unwrap();
    for pass in &preview.outputs {
        let bytes = fs::read(output.join(format!("{pass}.exr"))).unwrap();
        assert_eq!(&bytes[..4], &20000630_u32.to_le_bytes(), "{pass}");
    }
}
