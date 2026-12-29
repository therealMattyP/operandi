//! `operandi.lwFile` in the app (UIC-160, UIC-162): a material bake with
//! `background:true` runs on a worker behind a progress window; every
//! other action runs at once (interchange/lw_files.rs).
use crate::*;
use operandi_core::interchange::lw_files::Invocation;
mod progress;
pub(crate) use progress::BakeJob;
#[cfg(test)]
use std::path::Path;

impl Operandi {
    pub(super) fn lw_file_command(&mut self, args: &[String]) -> std::result::Result<(), String> {
        let invocation = Invocation::bind(args)?;
        if self.lwo_bake_job.is_some() {
            return Err("Finish or cancel the material bake first".into());
        }
        if let Some(task) = invocation.background(&self.editor)? {
            self.lwo_bake_job = Some(BakeJob::start(task)?);
            self.status = "Baking the selected material channel…".into();
            return Ok(());
        }
        self.status = invocation.execute(&mut self.editor, &mut |_| true)?;
        Ok(())
    }
}

#[test]
fn lw_file_material_exports_write_new_files_only() {
    let root = std::env::temp_dir().join(format!("LW File {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let mut app = Operandi::empty_at(root.join("data"));
    app.editor.scene.new_mesh().unwrap();
    let id = app.editor.scene.selected_items()[0];
    app.editor.scene.item_mut(id).unwrap().mesh =
        operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
            .unwrap()
            .into();
    check_material_buttons(&mut app, id, &root);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(test)]
fn check_material_buttons(app: &mut Operandi, id: u64, root: &Path) {
    use glam::DVec2;

    app.editor.scene.select_item(Some(id));
    let mesh = &mut app.editor.scene.item_mut(id).unwrap().mesh;
    mesh.faces[0].material = "Blue Paint".into();
    let mut rows: Vec<_> = mesh
        .faces
        .iter()
        .map(|f| vec![None; f.vertices.len()])
        .collect();
    rows[0] = vec![
        Some(DVec2::ZERO),
        Some(DVec2::X),
        Some(DVec2::ONE),
        Some(DVec2::Y),
    ];
    mesh.uv_maps.insert("Map A".into(), rows);
    app.editor
        .scene
        .shader_tree
        .ensure_material("Blue Paint", &Default::default())
        .unwrap();
    let output = root.join("Paint Roughness.png");
    let bake = |channel: &str, file: &Path| {
        format!(
            "operandi.lwFile action:bake material:{{Blue Paint}} uvMap:{{Map A}} channel:{channel} udim:1001 width:8 height:4 background:true file:{{{}}}",
            file.display()
        )
    };
    app.execute(&bake("roughness", &output));
    assert!(app.lwo_bake_job.is_some(), "{}", app.status);
    finish_bake(app);
    assert!(
        output.is_file() && app.status.contains("32 covered") && app.status.contains("tile 1001"),
        "{}",
        app.status
    );
    app.execute(&bake("roughness", &output));
    finish_bake(app);
    assert!(app.status.contains("exists"), "{}", app.status);
    let normal = root.join("No Normal.png");
    app.execute(&bake("normalMap", &normal));
    finish_bake(app);
    assert!(
        !normal.exists() && app.status.contains("normal map"),
        "{}",
        app.status
    );
    let source = root.join("Missing Source.mtlx");
    app.execute(&format!(
        "operandi.lwFile action:sourceMaterialX material:{{Blue Paint}} file:{{{}}}",
        source.display()
    ));
    assert!(
        !source.exists() && app.status.contains("LWO3"),
        "{}",
        app.status
    );
}

#[cfg(test)]
fn finish_bake(app: &mut Operandi) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while app.lwo_bake_job.is_some() {
        assert!(std::time::Instant::now() < deadline, "{}", app.status);
        app.poll_lwo_bake();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn lw_file_scene_copy_only_saves_to_a_fresh_sibling() {
    use operandi_core::interchange::lws;
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("LWS Copy {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let original = root.join("Layout shot.lws");
    let copy = root.join("Moved goal.lws");
    let saved = root.join("Native shot.opscene");
    let bytes = "LWSC\n8\nCurrentFrame 6\nFramesPerSecond 24\nAddNullObject 10000008 Goal\nObjectMotion\nNumChannels 1\nChannel 0\n{ Envelope\n  1\n  Key 1 0 0 0 0 0 0 0 0\n  Behaviors 1 1\n}\nAddCamera 30000000\nCameraName First\nFrameSize 1920 1080\nAddCamera 3000000A\nCameraName Second\nFrameSize 1440 1080\nResolutionMultiplier 0.5\nPixelAspect 1.3333333333333333\nCurrentCamera 1\n";
    std::fs::write(&original, bytes).unwrap();
    let mut app = Operandi::empty_at(root.join("open"));
    app.request_open_path(original.clone());
    assert_eq!(app.editor.scene.render.frame, [960, 540], "{}", app.status);
    let camera = app.editor.scene.render_camera().unwrap();
    assert_eq!(
        lws::layout_item_id(app.editor.scene.item(camera).unwrap()),
        Some(0x3000000a)
    );
    assert_eq!(app.editor.scene.time.current_frame(), 6);
    app.import_message = None;
    let goal = app.editor.scene.items[0].id;
    app.editor.scene.select_item(Some(goal));
    app.execute(&format!(
        "operandi.channel.setValues channels:{goal}:pos.X values:3"
    ));
    assert_eq!(
        app.editor.scene.item(goal).unwrap().transform.translation.x,
        3.,
        "{}",
        app.status
    );
    app.execute(&format!("scene.saveAs filename:{{{}}}", saved.display()));
    assert!(saved.exists(), "{}", app.status);
    drop(app);

    // A second app instance proves this is a disk reopen, not a tab switch.
    let mut app = Operandi::empty_at(root.join("reopen"));
    app.request_open_path(saved.clone());
    assert_eq!(app.path.as_deref(), Some(saved.as_path()), "{}", app.status);
    assert_eq!(app.editor.scene.render.frame, [960, 540]);
    assert_eq!(
        lws::layout_item_id(app.editor.scene.item(goal).unwrap()),
        Some(0x10000008)
    );
    let line = |action: &str| {
        format!(
            "operandi.lwFile action:{action} shot:{{{}}} file:{{{}}}",
            original.display(),
            copy.display()
        )
    };
    app.editor.scene.select_item(None);
    app.execute(&line("sceneCopy"));
    assert!(!copy.exists());
    assert!(app.status.contains("Select original"), "{}", app.status);
    app.editor.scene.select_item(Some(goal));
    let before = app.editor.scene.clone();
    app.execute(&format!(
        "operandi.lwFile action:sceneCopy shot:{{{}}}",
        original.display()
    ));
    assert!(!copy.exists());
    assert_eq!(app.editor.scene, before);
    // UIC-116, UIC-160. The second action shares the destination, but
    // ordinary object motion cannot be mistaken for a rig transfer.
    app.execute(&line("rigCopy"));
    assert!(!copy.exists());
    assert!(app.status.contains("original joint"), "{}", app.status);
    app.execute(&line("sceneCopy"));
    assert!(copy.is_file(), "{}", app.status);
    assert_eq!(app.editor.scene, before);
    assert_eq!(std::fs::read_to_string(&original).unwrap(), bytes);
    assert_eq!(
        std::fs::read_to_string(&copy).unwrap(),
        bytes.replace("Key 1", "Key 3")
    );
    app.execute(&line("sceneCopy"));
    assert!(app.status.contains("exists"), "{}", app.status);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn lws_open_without_an_explicit_display_size_keeps_new_scene_settings() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("LWS Display {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let original = root.join("No frame.lws");
    std::fs::write(&original, "LWSC\n8\nAddCamera 30000000\nCameraName Main\n").unwrap();
    let mut expected = Scene::default();
    expected.use_new_scene_render_settings();
    let mut app = Operandi::empty_at(root.join("data"));
    app.request_open_path(original);
    assert_eq!(app.editor.scene.render, expected.render);
    assert_eq!(app.editor.scene.items[0].name, "Main");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn lw_file_rig_copy_turns_an_original_joint_only() {
    use operandi_core::interchange::lws;
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("LWS Rig {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let original = root.join("Original.lws");
    let target = root.join("Turned.lws");
    let keys: String = (0..9)
        .map(|index| {
            let v = usize::from(index >= 6);
            format!("Channel {index}\n{{ Envelope\n  1\n  Key {v} 0 3 0 0 0 0 0 0\n  Behaviors 1 1\n}}\n")
        })
        .collect();
    let text = format!(
        "LWSC\n8\nAddNullObject 10000001 Rig\nAddBone 40000001\nBoneName Test\nBoneType 0\nBoneActive 0\nBoneRestPosition 0 0 0\nBoneRestDirection 0 0 0\nBoneRestLength 1\nParentItem 10000001\nBoneMotion\nNumChannels 9\n{keys}RotationOrder 3\nEndBones\n"
    );
    std::fs::write(&original, &text).unwrap();
    let mut app = Operandi::empty_at(root.join("data"));
    app.request_open_path(original.clone());
    app.import_message = None;
    let joint = app
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.is_joint())
        .unwrap()
        .id;
    app.editor.scene.select_item(Some(joint));
    app.editor
        .scene
        .item_mut(joint)
        .unwrap()
        .transform
        .rotation
        .y = -0.25;
    let before = app.editor.scene.clone();
    app.execute(&format!(
        "operandi.lwFile action:rigCopy shot:{{{}}} file:{{{}}}",
        original.display(),
        target.display()
    ));
    assert!(target.exists(), "{}", app.status);
    assert_eq!(app.editor.scene, before);
    assert_eq!(std::fs::read_to_string(&original).unwrap(), text);
    let raw = std::fs::read(&target).unwrap();
    let after = lws::read_layout_2025(&raw, &target).unwrap();
    assert_eq!(after.scene.item(joint).unwrap().transform.rotation.y, -0.25);
    assert!(app.status.contains("Saved selected rig edits"));
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}
