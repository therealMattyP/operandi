//! Chinese (non-ASCII) file and item names: save, reopen, export and import
//! must all keep working, not just display (issue #1100, Windows tester).
use glam::DVec3;
use operandi_core::interchange::{self, ExportFormat};
use operandi_core::{Face, Mesh, Scene, persistence};
use std::path::PathBuf;

const FOLDER: &str = "文件夹-тест-日本語";
const FILE: &str = "模型 测试";
const ITEM: &str = "立方体 项目";

fn folder() -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("operandi-unicode-{}", std::process::id()))
        .join(FOLDER);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn scene_with_chinese_item() -> Scene {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let item = scene.items.last_mut().unwrap();
    item.name = ITEM.into();
    item.mesh = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.), DVec3::Y],
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    }
    .into();
    scene
}

#[test]
fn a_scene_saves_and_reopens_under_a_chinese_path_and_item_name() {
    let path = folder().join(format!("{FILE}.opscene"));
    let scene = scene_with_chinese_item();
    persistence::save(&path, &scene).unwrap();
    let back = persistence::load(&path).unwrap();
    assert_eq!(back.items.last().unwrap().name, ITEM);
}

#[test]
fn obj_exports_and_imports_under_a_chinese_path() {
    let path = folder().join(format!("{FILE}.obj"));
    let scene = scene_with_chinese_item();
    interchange::export(&path, &scene, ExportFormat::Obj).unwrap();
    assert!(path.is_file());
    interchange::import(&path).unwrap();
}
