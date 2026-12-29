//! Bake items (render/bake_items): settings and lists, what one bakes, what is
//! wrong with it, file names, undo, and save/reopen at native version 185.
use glam::DVec2;
use operandi_core::bake_items::checks::{BakeProblem, bake_problems};
use operandi_core::bake_items::files::bake_files;
use operandi_core::bake_items::{BakeFormat, BakeItem, BakePlan, BakeRequest};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn fails(e: &mut Editor, text: &str) -> String {
    let before = e.scene.clone();
    let err = line(e, text).expect_err(text);
    assert!(e.scene == before, "{text} changed the scene");
    err
}
fn item(e: &Editor) -> BakeItem {
    e.scene.bake_items[0].clone()
}
fn plan(e: &Editor) -> BakePlan {
    BakePlan::new(&e.scene, &item(e))
}
fn output_names(plan: &BakePlan) -> Vec<&str> {
    plan.outputs.iter().map(|o| o.name.as_str()).collect()
}
fn problems(e: &Editor) -> Vec<BakeProblem> {
    bake_problems(&e.scene, &item(e))
}
fn says(e: &Editor, stops: bool, text: &str) {
    let found = problems(e);
    let one = |p: &BakeProblem| p.stops == stops && p.text.contains(text);
    assert!(found.iter().any(one), "{text}: {found:?}");
}

/// A new mesh item: a unit square filling the UV map `map`.
fn square(e: &mut Editor, name: &str, map: &str) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    let corners = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(DVec2::from);
    item.mesh.vertices = corners.iter().map(|c| c.extend(0.)).collect();
    let face = Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: Default::default(),
        smooth: false,
        part: None,
        material_label: None,
    };
    item.mesh.faces = vec![face].into();
    let uvs = vec![corners.map(Some).to_vec()];
    item.mesh.uv_maps.insert(map.into(), uvs);
    item.id
}

/// Squares Low (UV map Bake), High and Other (UV map Texture), and one
/// bake item into Bake.
fn scene() -> (Editor, [u64; 3]) {
    let mut e = Editor::default();
    let ids = [("Low", "Bake"), ("High", "Texture"), ("Other", "Texture")]
        .map(|(name, map)| square(&mut e, name, map));
    ok(&mut e, "operandi.bake.item.add uvMap:Bake");
    (e, ids)
}

#[test]
fn a_new_item_has_the_measured_defaults() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.bake.item.add");
    let made = item(&e);
    assert_eq!(made.name, "Bake Item");
    let same = BakeItem {
        id: made.id,
        name: made.name.clone(),
        ..BakeItem::default()
    };
    assert_eq!(made, same);
    assert_eq!((made.width, made.height), (1024, 1024));
    assert_eq!((made.udim_start, made.udim_end), (1001, 1001));
    says(&e, true, "Pick the UV map");
}

#[test]
fn every_change_is_one_undo_step_and_refused_ones_change_nothing() {
    let (mut e, [low, high, _]) = scene();
    let fresh = item(&e);
    let revision = e.revision;
    ok(
        &mut e,
        "operandi.bake.item.set width:512 fromSource:true format:{TIFF (16-bit)}",
    );
    assert_ne!(e.revision, revision, "panels see the change");
    let set = item(&e);
    assert_eq!((set.width, set.from_source), (512, true));
    assert_eq!(set.format, BakeFormat::Tiff16);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(item(&e), fresh);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(item(&e), set);

    ok(
        &mut e,
        &format!("operandi.bake.item.link list:targets ids:{low},High"),
    );
    ok(
        &mut e,
        "operandi.bake.item.link list:targets mode:remove ids:Low",
    );
    assert_eq!(item(&e).targets, [high]);
    ok(
        &mut e,
        "operandi.bake.item.link list:targets mode:set ids:Low",
    );
    assert_eq!(item(&e).targets, [low]);

    fails(&mut e, "operandi.bake.item.set width:0");
    fails(&mut e, "operandi.bake.item.set height:9 distance:-1");
    fails(&mut e, "operandi.bake.item.set format:gif");
    fails(&mut e, "operandi.bake.item.set udimStart:1000");
    fails(&mut e, "operandi.bake.item.link list:targets ids:Nobody");
    fails(&mut e, "operandi.bake.item.link list:lamps");
    ok(&mut e, "operandi.bake.item.delete items:{Bake Item}");
    assert!(e.scene.bake_items.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.bake_items.len(), 1);
}

#[test]
fn lists_fill_from_the_selected_and_inactive_meshes() {
    let (mut e, [low, high, other]) = scene();
    e.scene.selection.item = Some(low);
    e.scene.selection.also = Default::default();
    ok(&mut e, "operandi.bake.item.link list:targets");
    ok(&mut e, "operandi.bake.item.link list:sources from:inactive");
    let mut sources = item(&e).sources;
    sources.sort_unstable();
    // The scene's starting mesh may be there too.
    assert!(sources.contains(&high) && sources.contains(&other));
    assert!(!sources.contains(&low));
    assert_eq!(item(&e).targets, [low]);
}

#[test]
fn empty_lists_mean_the_meshes_with_and_without_the_uv_map() {
    let (mut e, [low, high, other]) = scene();
    assert_eq!(plan(&e).targets, [low]);
    assert_eq!(plan(&e).sources, None);
    // Nowhere to look: the target's own look.
    ok(&mut e, "operandi.bake.item.set fromSource:true");
    assert_eq!(plan(&e).sources, None);
    says(&e, false, "no Distance and no cage");
    ok(&mut e, "operandi.bake.item.set distance:0.1");
    assert_eq!(plan(&e).sources, Some(vec![high, other]));
    ok(&mut e, "operandi.bake.item.link list:sources ids:High");
    assert_eq!(plan(&e).sources, Some(vec![high]));
    // A second mesh with the map is a target until one is listed.
    let mesh = &mut e.scene.item_mut(other).unwrap().mesh;
    let map = mesh.uv_maps["Texture"].clone();
    mesh.uv_maps.insert("Bake".into(), map);
    assert_eq!(plan(&e).targets, [low, other]);
    ok(&mut e, "operandi.bake.item.link list:targets ids:Low");
    assert_eq!(plan(&e).targets, [low]);
    assert_eq!(problems(&e), []);
}

#[test]
fn hidden_meshes_bake_only_when_the_item_says_so() {
    let (mut e, [low, ..]) = scene();
    e.scene.item_mut(low).unwrap().visible = false;
    says(&e, true, "Hidden: Low");
    assert!(!plan(&e).scene.item(low).unwrap().visible);
    ok(&mut e, "operandi.bake.item.set hiddenTargets:true");
    assert_eq!(problems(&e), []);
    assert!(plan(&e).scene.item(low).unwrap().visible);
    assert!(!e.scene.item(low).unwrap().visible, "the scene stays");
}

#[test]
fn it_bakes_the_enabled_outputs_or_the_listed_ones() {
    let (mut e, _) = scene();
    ok(&mut e, "operandi.render.addOutput effect:Depth");
    let all = plan(&e);
    let all = output_names(&all);
    // The starting tree's Alpha rides along in Final Color's alpha.
    assert_eq!(all.len(), 2, "{all:?}");
    let depth = all
        .iter()
        .find(|n| n.contains("Depth"))
        .unwrap()
        .to_string();
    ok(
        &mut e,
        &format!("operandi.bake.item.link list:outputs ids:{{{depth}}}"),
    );
    assert_eq!(output_names(&plan(&e)), [depth.as_str()]);

    let id = item(&e).outputs[0];
    let node = |e: &mut Editor| {
        let at = e.scene.shader_tree.nodes.iter().position(|n| n.id == id);
        at.unwrap()
    };
    let at = node(&mut e);
    e.scene.shader_tree.nodes[at].layer.enable = false;
    says(&e, true, "switched off");
    ok(&mut e, "operandi.bake.item.set hiddenOutputs:true");
    assert_eq!(output_names(&plan(&e)), [depth.as_str()]);
    assert_eq!(problems(&e), []);
}

#[test]
fn what_would_come_out_empty_is_said_first() {
    let (mut e, [low, ..]) = scene();
    assert_eq!(problems(&e), []);
    ok(&mut e, "operandi.bake.item.set uvMap:Gone");
    says(&e, true, "No mesh has a UV map named Gone");
    ok(&mut e, "operandi.bake.item.link list:targets ids:Low,High");
    says(&e, true, "No UV map named Gone on Low and High");
    ok(&mut e, "operandi.bake.item.set uvMap:Bake");
    says(&e, false, "on High, left out");
    ok(
        &mut e,
        "operandi.bake.item.link list:targets mode:set ids:Low",
    );

    ok(
        &mut e,
        "operandi.bake.item.set udim:true udimStart:1012 udimEnd:1011",
    );
    says(&e, true, "first UDIM tile is after");
    ok(&mut e, "operandi.bake.item.set udimEnd:1012");
    says(&e, true, "in the UDIM tiles");
    ok(&mut e, "operandi.bake.item.set udimStart:1001");
    assert_eq!(problems(&e), []);

    ok(
        &mut e,
        "operandi.bake.item.set udim:false fromSource:true cage:Shell",
    );
    says(&e, true, "No morph map named Shell");
    ok(&mut e, "operandi.bake.item.set distance:1");
    says(&e, false, "Distance is used there");
    let mesh = &mut e.scene.item_mut(low).unwrap().mesh;
    mesh.attributes
        .relative_morphs
        .insert("Shell".into(), Default::default());
    assert_eq!(problems(&e), []);
}

#[test]
fn files_that_could_not_be_saved_are_said_first() {
    let (mut e, _) = scene();
    ok(&mut e, "operandi.render.addOutput effect:Depth");
    ok(&mut e, "operandi.bake.item.set save:true");
    says(&e, true, "Pick the folder");
    says(&e, true, "Type a file name");
    ok(
        &mut e,
        "operandi.bake.item.set folder:/no/such/folder pattern:img",
    );
    says(&e, true, "There is no folder /no/such/folder");
    says(&e, true, "to the same file");
    let folder = std::env::temp_dir();
    ok(
        &mut e,
        &format!("operandi.bake.item.set folder:{{{}}}", folder.display()),
    );
    ok(&mut e, "operandi.bake.item.set pattern:{img_<output>}");
    assert_eq!(problems(&e), []);
    // One file holds every output.
    ok(
        &mut e,
        "operandi.bake.item.set pattern:img format:{OpenEXR Multilayer}",
    );
    assert_eq!(problems(&e), []);
    let files = bake_files(&e.scene, &item(&e), &["A", "B"], 1001);
    assert_eq!(files, [folder.join("img.exr")]);
}

#[test]
fn a_udim_number_ends_the_file_name() {
    let (mut e, _) = scene();
    ok(
        &mut e,
        "operandi.bake.item.set pattern:{wall_<output>_<FFFF>} udim:true",
    );
    let files = bake_files(&e.scene, &item(&e), &["A", "B"], 1012);
    let names: Vec<_> = files.iter().map(|f| f.to_str().unwrap()).collect();
    let frame = animation::frames(e.scene.time.rate, e.scene.time.current).round();
    let expected = ["A", "B"].map(|o| format!("wall_{o}_{frame:04}_1012.png"));
    assert_eq!(names, expected);
}

#[test]
fn bake_asks_the_app_for_all_of_them_or_the_named_ones() {
    let (mut e, _) = scene();
    ok(&mut e, "operandi.bake.item.add");
    let ids: Vec<u64> = e.scene.bake_items.iter().map(|b| b.id).collect();
    assert_eq!(e.scene.bake_items[1].name, "Bake Item (2)");
    ok(&mut e, "operandi.bake.item.bake");
    ok(
        &mut e,
        &format!("operandi.bake.item.bake items:{},{}", ids[1], ids[0]),
    );
    ok(&mut e, "operandi.bake.item.bake index:1");
    ok(&mut e, "operandi.bake.item.bake cancel:true");
    let asked = std::mem::take(&mut e.anim.bake_requests);
    let bake = |items| BakeRequest::Bake {
        items,
        create_folders: false,
    };
    assert_eq!(
        asked,
        [
            bake(ids.clone()),
            bake(vec![ids[1], ids[0]]),
            bake(vec![ids[1]]),
            BakeRequest::Cancel,
        ]
    );
    assert!(fails(&mut e, "operandi.bake.item.bake index:2").contains("there are 2"));
    let read = line(&mut e, "operandi.bake.item.query").unwrap().unwrap();
    let read: serde_json::Value = serde_json::from_str(&read).unwrap();
    assert_eq!(read[1]["problems"][0]["stops"], true);
}

#[test]
fn bake_items_save_and_reopen_as_version_183() {
    let version = |bytes: &[u8]| {
        let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        doc["version"].as_u64().unwrap()
    };
    let plain = persistence::encode(&Editor::default().scene).unwrap();
    assert!(version(&plain) < 185);
    let (mut e, _) = scene();
    ok(
        &mut e,
        "operandi.bake.item.set distance:0.25 udim:true pattern:{a_<output>}",
    );
    ok(
        &mut e,
        "operandi.bake.item.link list:sources ids:High,Other",
    );
    let saved = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&saved), 185);
    assert_eq!(
        persistence::decode(&saved).unwrap().bake_items,
        e.scene.bake_items
    );
    let older = String::from_utf8(saved).unwrap();
    let older = older.replacen("\"version\":185", "\"version\":179", 1);
    let older = older.replacen("\"version\": 185", "\"version\": 179", 1);
    assert!(persistence::decode(older.as_bytes()).is_err());
}

#[test]
fn the_border_is_cut_at_45_degrees() {
    let side = 9;
    let mut covered = vec![false; 81];
    covered[4 * 9 + 4] = true;
    let border = bake::padding::DilationMap::cut_corners(&covered, side, side, 3);
    for y in 0..9_i32 {
        for x in 0..9_i32 {
            let steps = (x - 4).abs() + (y - 4).abs();
            let filled = border.has_value((y * 9 + x) as usize);
            assert_eq!(filled, steps <= 3, "at {x}, {y}");
        }
    }
}

#[test]
fn a_tangent_normal_is_listed_like_an_output() {
    let (mut e, _) = scene();
    let enabled = e.scene.shader_tree.render_outputs();
    assert_eq!(plan(&e).tangent_normal, None);
    // Listed alone it is the only picture; beside others it comes last.
    ok(&mut e, "operandi.bake.item.set tangentNormal:true");
    assert_eq!(output_names(&plan(&e)), ["Tangent Normal"]);
    assert_eq!(plan(&e).tangent_normal, Some(0));
    assert_eq!(problems(&e), []);
    let after = e.scene.shader_tree.render_outputs();
    assert_eq!(after, enabled, "the scene keeps its outputs");
    let list = format!("operandi.bake.item.link list:outputs ids:{}", enabled[0].id);
    ok(&mut e, &list);
    let both = plan(&e);
    assert_eq!(output_names(&both), [&enabled[0].name, "Tangent Normal"]);
    assert_eq!(both.tangent_normal, Some(1));
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(!item(&e).tangent_normal);
}
