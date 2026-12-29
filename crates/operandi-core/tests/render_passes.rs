//! Render passes (render_passes.rs): pass groups of channels, passes that
//! store overrides, one active pass per group, edits while active going
//! into the pass, undo, save/reopen at native version 73.
use glam::DVec3;
use operandi_core::render_passes::ChannelAddr;
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn version(bytes: &[u8]) -> u64 {
    let doc: serde_json::Value = serde_json::from_slice(bytes).unwrap();
    doc["version"].as_u64().unwrap()
}

/// A mesh at x = 1 and a pass group "Looks" with its pos.X and visible,
/// passes Left (x = -5), Hidden (visible off) and Plain (stores nothing).
fn scene() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    e.scene.item_mut(a).unwrap().transform.translation = DVec3::new(1., 0., 0.);
    ok(
        &mut e,
        &format!("operandi.passGroup.create name:Looks channels:{a}:pos.X,{a}:visible"),
    );
    let g = e.scene.current_pass_group().unwrap().id;
    for name in ["Left", "Hidden", "Plain"] {
        ok(&mut e, &format!("operandi.pass.create name:{name}"));
    }
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Left channel:{a}:pos.X value:-5"),
    );
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Hidden channel:{a}:visible value:No"),
    );
    (e, a, g)
}
fn x(e: &Editor, a: u64) -> f64 {
    e.scene.item(a).unwrap().transform.translation.x
}
fn visible(e: &Editor, a: u64) -> String {
    render_passes::read(&e.scene, &ChannelAddr::item(a, "visible")).unwrap()
}
fn pass(e: &Editor, g: u64, name: &str) -> u64 {
    e.scene
        .pass_group(g)
        .unwrap()
        .passes
        .iter()
        .find(|p| p.name == name)
        .unwrap()
        .id
}

#[test]
fn storing_values_in_inactive_passes_leaves_the_scene_alone() {
    let (e, a, g) = scene();
    assert_eq!(x(&e, a), 1.);
    assert_eq!(visible(&e, a), "Default");
    let group = e.scene.pass_group(g).unwrap();
    assert_eq!(group.active, None);
    let left = pass(&e, g, "Left");
    let plain = pass(&e, g, "Plain");
    let px = ChannelAddr::item(a, "pos.X");
    assert_eq!(group.value(&e.scene, left, &px), Some(("-5".into(), true)));
    // Plain stores nothing: it shows the base and says so.
    assert_eq!(group.value(&e.scene, plain, &px), Some(("1".into(), false)));
}

#[test]
fn activating_switches_values_and_deactivating_puts_the_base_back() {
    let (mut e, a, g) = scene();
    let steps = e.history.undo.len();
    ok(&mut e, "operandi.pass.activate pass:Left");
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    assert_eq!(x(&e, a), -5.);
    assert_eq!(visible(&e, a), "Default");
    ok(&mut e, "operandi.pass.activate pass:Hidden");
    assert_eq!(x(&e, a), 1., "Hidden stores no pos.X: back to base");
    assert_eq!(visible(&e, a), "No");
    ok(&mut e, "operandi.pass.activate pass:Plain");
    assert_eq!((x(&e, a), visible(&e, a).as_str()), (1., "Default"));
    ok(&mut e, "operandi.pass.activate pass:Left");
    ok(&mut e, "operandi.pass.activate pass:none group:Looks");
    assert_eq!(x(&e, a), 1.);
    assert_eq!(e.scene.pass_group(g).unwrap().active, None);
    assert!(e.scene.pass_group(g).unwrap().base.is_empty());
    // Undo walks back through the switches.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(x(&e, a), -5.);
    assert_eq!(
        e.scene.pass_group(g).unwrap().active,
        Some(pass(&e, g, "Left"))
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(x(&e, a), 1.);
    assert_eq!(
        e.scene.pass_group(g).unwrap().active,
        Some(pass(&e, g, "Plain"))
    );
}

#[test]
fn an_edit_while_a_pass_is_active_goes_into_that_pass() {
    let (mut e, a, g) = scene();
    ok(&mut e, "operandi.pass.activate pass:Plain");
    ok(
        &mut e,
        &format!("item.channel item:{a} name:visible value:No"),
    );
    let plain = pass(&e, g, "Plain");
    let vis = ChannelAddr::item(a, "visible");
    assert_eq!(
        e.scene
            .pass_group(g)
            .unwrap()
            .pass(plain)
            .unwrap()
            .values
            .get(&vis),
        Some(&"No".to_string())
    );
    ok(&mut e, "operandi.pass.activate pass:Left");
    assert_eq!(visible(&e, a), "Default", "the base stayed as it was");
    ok(&mut e, "operandi.pass.activate pass:Plain");
    assert_eq!(visible(&e, a), "No");
    // A channel outside the group is not taken in.
    ok(
        &mut e,
        &format!("item.channel item:{a} name:label value:Hi"),
    );
    assert!(
        !e.scene
            .pass_group(g)
            .unwrap()
            .pass(plain)
            .unwrap()
            .values
            .contains_key(&ChannelAddr::item(a, "label"))
    );
}

#[test]
fn editing_the_active_pass_from_the_table_reaches_the_scene() {
    let (mut e, a, g) = scene();
    ok(&mut e, "operandi.pass.activate pass:Left");
    let steps = e.history.undo.len();
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Left channel:{a}:pos.X value:-7"),
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    assert_eq!(x(&e, a), -7.);
    ok(
        &mut e,
        &format!("operandi.pass.clearValue pass:Left channel:{a}:pos.X"),
    );
    assert_eq!(x(&e, a), 1., "cleared: the pass inherits the base");
    let left = pass(&e, g, "Left");
    assert!(
        e.scene
            .pass_group(g)
            .unwrap()
            .pass(left)
            .unwrap()
            .values
            .is_empty()
    );
}

#[test]
fn bad_values_and_foreign_channels_are_refused_and_change_nothing() {
    let (mut e, a, _) = scene();
    let before = e.scene.clone();
    let steps = e.history.undo.len();
    assert!(
        line(
            &mut e,
            &format!("operandi.pass.setValue pass:Left channel:{a}:visible value:purple"),
        )
        .is_err()
    );
    assert!(
        line(
            &mut e,
            &format!("operandi.pass.setValue pass:Left channel:{a}:pos.Y value:1"),
        )
        .is_err(),
        "pos.Y isn't in the group"
    );
    assert!(line(&mut e, "operandi.pass.activate pass:Nope").is_err());
    assert!(line(&mut e, "operandi.pass.create group:Nope").is_err());
    assert_eq!(e.scene, before);
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn deleting_the_active_pass_or_group_puts_the_base_back() {
    let (mut e, a, g) = scene();
    ok(&mut e, "operandi.pass.activate pass:Left");
    ok(&mut e, "operandi.pass.delete pass:Left");
    assert_eq!(x(&e, a), 1.);
    assert_eq!(e.scene.pass_group(g).unwrap().active, None);
    ok(&mut e, "operandi.pass.activate pass:Hidden");
    ok(&mut e, "operandi.passGroup.delete");
    assert_eq!(visible(&e, a), "Default");
    assert!(e.scene.render_passes.groups.is_empty());
    assert_eq!(e.scene.render_passes.current, None);
}

#[test]
fn deleting_an_item_drops_its_channels_from_every_pass() {
    let (mut e, a, g) = scene();
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.passGroup.addChannels channels:{b}:pos.Z"),
    );
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Left channel:{b}:pos.Z value:3"),
    );
    e.scene.selection.item = Some(b);
    ok(&mut e, &format!("item.delete item:{b}"));
    let group = e.scene.pass_group(g).unwrap();
    assert_eq!(group.channels.len(), 2);
    assert!(group.passes.iter().all(|p| {
        p.values
            .keys()
            .all(|k| k.target == render_passes::AddrTarget::Item(a))
    }));
}

#[test]
fn passes_save_and_reopen_at_version_73() {
    let (mut e, a, g) = scene();
    ok(&mut e, "operandi.pass.activate pass:Left");
    ok(&mut e, "operandi.pass.setRender pass:Plain value:false");
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 73);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.render_passes, e.scene.render_passes);
    assert_eq!(back.item(a).unwrap().transform.translation.x, -5.);
    let group = back.pass_group(g).unwrap();
    assert_eq!(group.render_list().len(), 2);
    // A scene without passes keeps its older number.
    let plain = Editor::default();
    assert!(version(&persistence::encode(&plain.scene).unwrap()) < 73);
    // A v72 file can't hold passes.
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 72.into();
    assert!(persistence::decode(&serde_json::to_vec(&doc).unwrap()).is_err());
}

#[test]
fn duplicate_rename_move_sort_and_unique_names() {
    let (mut e, _, g) = scene();
    ok(&mut e, "operandi.pass.duplicate pass:Left");
    let names = |e: &Editor| -> Vec<String> {
        e.scene
            .pass_group(g)
            .unwrap()
            .passes
            .iter()
            .map(|p| p.name.clone())
            .collect()
    };
    assert_eq!(names(&e), ["Left", "Left (2)", "Hidden", "Plain"]);
    let copy = pass(&e, g, "Left (2)");
    assert_eq!(
        e.scene
            .pass_group(g)
            .unwrap()
            .pass(copy)
            .unwrap()
            .values
            .len(),
        1,
        "the copy keeps the values"
    );
    assert!(line(&mut e, "operandi.pass.rename pass:Hidden name:Left").is_err());
    ok(&mut e, "operandi.pass.rename pass:Hidden name:Off");
    ok(&mut e, "operandi.pass.move pass:Plain to:0");
    assert_eq!(names(&e), ["Plain", "Left", "Left (2)", "Off"]);
    ok(&mut e, "operandi.pass.sort");
    assert_eq!(names(&e), ["Left", "Left (2)", "Off", "Plain"]);
    // Two passes with one name (as an import could make) get made unique.
    let s = &mut e.scene;
    let gi = s
        .render_passes
        .groups
        .iter()
        .position(|x| x.id == g)
        .unwrap();
    s.render_passes.groups[gi].passes[1].name = "Left".into();
    assert_eq!(e.scene.pass_group(g).unwrap().duplicate_names(), ["Left"]);
    ok(&mut e, "operandi.pass.uniqueNames");
    assert!(e.scene.pass_group(g).unwrap().duplicate_names().is_empty());
}

#[test]
fn channel_addresses_read_and_write_as_text() {
    for t in ["3:pos.X", "layer:7:opacity", "scene:fps"] {
        let a = ChannelAddr::parse(t).unwrap();
        assert_eq!(a.text(), t);
    }
    assert_eq!(
        ChannelAddr::parse("item:3:pos.X").unwrap(),
        ChannelAddr::item(3, "pos.X")
    );
    for bad in ["", "pos.X", "x:pos", "layer:7", "scene:"] {
        assert!(ChannelAddr::parse(bad).is_err(), "{bad}");
    }
    let mut names = ["Pass 10", "pass 2", "Pass 1"];
    names.sort_by_key(|n| render_passes::natural(n));
    assert_eq!(names, ["Pass 1", "pass 2", "Pass 10"]);
}

#[test]
fn a_batch_render_asks_the_app_for_one_picture_per_ticked_pass() {
    let (mut e, _, g) = scene();
    ok(&mut e, "operandi.pass.setRender pass:Hidden value:false");
    let before = e.scene.clone();
    ok(&mut e, "operandi.pass.render name:{Shot A} format:exr");
    assert_eq!(e.scene, before, "asking changes nothing in the scene");
    let req = e.anim.pass_requests.pop().unwrap();
    let render_passes::PassRequest::Render(batch) = req else {
        panic!("a render request")
    };
    let labels: Vec<&str> = batch.runs.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Left", "Plain"]);
    assert_eq!(batch.runs[0].activate, [(g, pass(&e, g, "Left"))]);
    assert_eq!(
        batch.path(std::path::Path::new("/r"), 1),
        std::path::PathBuf::from("/r/Shot A_Plain.exr")
    );
    ok(&mut e, "operandi.pass.render passes:Hidden");
    let Some(render_passes::PassRequest::Render(b)) = e.anim.pass_requests.pop() else {
        panic!()
    };
    assert_eq!(b.runs.len(), 1);
    assert!(b.frames.is_empty(), "a still by default");
    assert_eq!(b.pictures(), 1);
    // Frames: every pass over a range, run by run, the frame in the name.
    ok(&mut e, "operandi.pass.render start:-1 end:1 name:Shot");
    let Some(render_passes::PassRequest::Render(b)) = e.anim.pass_requests.pop() else {
        panic!()
    };
    assert_eq!(b.frames, [-1, 0, 1]);
    assert_eq!(b.pictures(), 6);
    assert_eq!(b.picture(4).0.label, "Plain");
    assert_eq!(b.picture(4).1, Some(0));
    assert_eq!(
        b.path(std::path::Path::new("/r"), 0),
        std::path::PathBuf::from("/r/Shot_Left_-0001.png")
    );
    assert_eq!(
        b.path(std::path::Path::new("/r"), 5),
        std::path::PathBuf::from("/r/Shot_Plain_0001.png")
    );
    ok(&mut e, "operandi.pass.render frames:true");
    let Some(render_passes::PassRequest::Render(b)) = e.anim.pass_requests.pop() else {
        panic!()
    };
    assert!(!b.frames.is_empty(), "the current range");
    assert!(line(&mut e, "operandi.pass.render start:3 end:1").is_err());
    assert!(line(&mut e, "operandi.pass.render format:tif").is_err());
    for p in ["Left", "Plain"] {
        ok(
            &mut e,
            &format!("operandi.pass.setRender pass:{p} value:false"),
        );
    }
    assert!(
        line(&mut e, "operandi.pass.render").is_err(),
        "nothing ticked"
    );
    assert_eq!(render_passes::safe_file_part("a/b: c?"), "a_b_ c_");
}

/// Two groups: Body (Left, Hidden, Plain) and Light (Warm, Cold) on a
/// light's intensity.
fn two_groups() -> (Editor, u64, u64, u64) {
    let (mut e, a, g) = scene();
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.passGroup.create name:Light channels:{b}:pos.Y"),
    );
    let l = e.scene.current_pass_group().unwrap().id;
    for (n, v) in [("Warm", 1), ("Cold", 2)] {
        ok(&mut e, &format!("operandi.pass.create name:{n}"));
        ok(
            &mut e,
            &format!("operandi.pass.setValue pass:{n} channel:{b}:pos.Y value:{v}"),
        );
    }
    let _ = a;
    (e, g, l, b)
}

#[test]
fn combinations_cross_render_and_become_a_pass_group() {
    let (mut e, g, l, b) = two_groups();
    ok(&mut e, "operandi.passCombo.addCross");
    assert_eq!(e.scene.render_passes.combinations.len(), 6);
    ok(&mut e, "operandi.passCombo.addCross");
    assert_eq!(e.scene.render_passes.combinations.len(), 6, "no duplicates");
    ok(&mut e, "operandi.passCombo.setRender all:true value:false");
    ok(&mut e, "operandi.passCombo.setRender index:0 value:true");
    ok(&mut e, "operandi.passCombo.setRender index:5 value:true");
    ok(&mut e, "operandi.pass.render combinations:true");
    let Some(render_passes::PassRequest::Render(batch)) = e.anim.pass_requests.pop() else {
        panic!()
    };
    let labels: Vec<&str> = batch.runs.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Left + Warm", "Plain + Cold"]);
    assert_eq!(
        batch.runs[1].activate,
        [(g, pass(&e, g, "Plain")), (l, pass(&e, l, "Cold"))]
    );
    // To a pass group: Left + Warm holds Left's pos.X, the base visible
    // and Warm's pos.Y.
    ok(&mut e, "operandi.passCombo.toGroup name:Shots");
    let shots = e.scene.current_pass_group().unwrap().clone();
    assert!(shots.output);
    assert_eq!(shots.passes.len(), 2);
    let lw = &shots.passes[0];
    assert_eq!(lw.name, "Left + Warm");
    let a = match shots.channels[0].target {
        render_passes::AddrTarget::Item(id) => id,
        _ => panic!(),
    };
    assert_eq!(lw.values[&ChannelAddr::item(a, "pos.X")], "-5");
    assert_eq!(lw.values[&ChannelAddr::item(a, "visible")], "Default");
    assert_eq!(lw.values[&ChannelAddr::item(b, "pos.Y")], "1");
    // The output group stays out of the categories, and running it again
    // replaces rather than adds.
    assert!(!render_passes::categories(&e.scene).contains(&shots.id));
    ok(&mut e, "operandi.passCombo.toGroup name:Shots");
    assert_eq!(e.scene.pass_group(shots.id).unwrap().passes.len(), 2);
    // Activating the combined pass shows what rendering the combination does.
    ok(&mut e, &format!("operandi.pass.activate pass:{}", lw.id));
    assert_eq!(x(&e, a), -5.);
    assert_eq!(e.scene.item(b).unwrap().transform.translation.y, 1.);
    // Deleting a pass drops it from rendering with a reason.
    ok(&mut e, "operandi.passCombo.setRender all:true value:false");
    ok(&mut e, "operandi.passCombo.setRender index:0 value:true");
    ok(&mut e, "operandi.pass.delete pass:Left group:Looks");
    assert!(line(&mut e, "operandi.pass.render combinations:true").is_err());
    // Categories narrow the cross product.
    ok(&mut e, "operandi.passCombo.remove all:true");
    ok(&mut e, "operandi.passCombo.categories groups:Light");
    ok(&mut e, "operandi.passCombo.addCross");
    assert_eq!(e.scene.render_passes.combinations.len(), 2);
    assert!(
        line(&mut e, "operandi.passCombo.add passes:Warm,Cold").is_err(),
        "one group twice"
    );
    let _ = g;
}

#[test]
fn rec_adds_every_changed_channel_and_an_active_pass_takes_the_new_value() {
    let (mut e, a, g) = scene();
    ok(&mut e, "operandi.pass.record enable:true");
    ok(
        &mut e,
        &format!("item.channel item:{a} name:visible value:No"),
    );
    // visible was already a member: nothing joins, the edit is base.
    let n = e.scene.pass_group(g).unwrap().channels.len();
    assert_eq!(n, 2);
    ok(&mut e, "operandi.pass.activate pass:Plain");
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    let before = e.scene.pass_group(g).unwrap().channels.len();
    ok(
        &mut e,
        &format!("item.channel item:{b} name:visible value:Yes"),
    );
    let group = e.scene.pass_group(g).unwrap();
    let vis = ChannelAddr::item(b, "visible");
    assert!(group.channels.contains(&vis), "joined the group");
    assert_eq!(group.channels.len(), before + 1, "only what changed");
    assert_eq!(group.base[&vis], "Default", "the old value is the base");
    let plain = pass(&e, g, "Plain");
    assert_eq!(group.pass(plain).unwrap().values[&vis], "Yes");
    ok(&mut e, "operandi.pass.activate pass:Left");
    assert_eq!(
        render_passes::read(&e.scene, &vis).as_deref(),
        Some("Default")
    );
    ok(&mut e, "operandi.pass.record enable:false");
    ok(
        &mut e,
        &format!("item.channel item:{b} name:label value:Hi"),
    );
    assert!(
        !e.scene
            .pass_group(g)
            .unwrap()
            .channels
            .contains(&ChannelAddr::item(b, "label"))
    );
}

#[test]
fn passes_from_items_show_each_item_once_and_grow_a_group() {
    let mut e = Editor::default();
    let mut ids = Vec::new();
    for _ in 0..3 {
        e.dispatch(Command::NewMesh).unwrap();
        ids.push(e.scene.active().unwrap().id);
    }
    let list = |v: &[u64]| v.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    ok(
        &mut e,
        &format!(
            "operandi.pass.fromItems group:Products items:{}",
            list(&ids[..2])
        ),
    );
    let g = e.scene.current_pass_group().unwrap().clone();
    assert_eq!(g.name, "Products");
    assert_eq!(g.passes.len(), 2);
    let name0 = e.scene.item(ids[0]).unwrap().name.clone();
    let p0 = g.passes.iter().find(|p| p.name == name0).unwrap();
    assert_eq!(p0.values[&ChannelAddr::item(ids[0], "visible")], "Default");
    assert_eq!(
        p0.values[&ChannelAddr::item(ids[1], "visible")],
        "No (Hide Children)"
    );
    // A third item: the old passes hide it too.
    ok(
        &mut e,
        &format!(
            "operandi.pass.fromItems group:Products items:{} hidden:off shown:on",
            list(&ids)
        ),
    );
    let g = e.scene.current_pass_group().unwrap();
    assert_eq!(g.passes.len(), 3, "existing passes are reused");
    for p in &g.passes {
        assert_eq!(p.values.len(), 3);
        assert_eq!(p.values.values().filter(|v| *v == "Yes").count(), 1);
    }
    assert!(line(&mut e, "operandi.pass.fromItems items:1 hidden:sideways").is_err());
}

#[test]
fn a_snapshot_freezes_the_selected_items_transforms() {
    let (mut e, a, _) = scene();
    e.scene.selection.item = Some(a);
    ok(&mut e, "operandi.pass.snapshot name:Pose");
    let g = e.scene.current_pass_group().unwrap();
    assert_eq!(g.name, "Snapshots");
    assert_eq!(g.channels.len(), 9);
    assert_eq!(g.passes[0].values[&ChannelAddr::item(a, "pos.X")], "1");
    ok(&mut e, "operandi.pass.snapshot name:Pose");
    assert_eq!(
        e.scene.current_pass_group().unwrap().passes[1].name,
        "Pose (2)"
    );
}

#[test]
fn csv_round_trips_as_a_patch() {
    let (mut e, a, g) = scene();
    let dir = std::env::temp_dir().join(format!("operandi-pass-csv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("looks.csv");
    ok(
        &mut e,
        &format!("operandi.passGroup.exportCsv path:{{{}}}", path.display()),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let rows = render_passes::csv_rows(&text);
    assert_eq!(rows[1], ["channel", "label", "Left", "Hidden", "Plain"]);
    // Change one value, clear one, leave the rest, add a pass.
    let patched =
        format!("channel,label,Left,Hidden,New\n{a}:pos.X,x,-9,~,4\n{a}:visible,v,,!,No\n");
    std::fs::write(&path, patched).unwrap();
    let before = e.scene.clone();
    assert!(
        line(
            &mut e,
            &format!("operandi.passGroup.importCsv path:{{{}}}", path.display())
        )
        .is_err(),
        "New is missing without create"
    );
    ok(
        &mut e,
        &format!(
            "operandi.passGroup.importCsv path:{{{}}} create:true dryRun:true",
            path.display()
        ),
    );
    assert_eq!(e.scene, before);
    let steps = e.history.undo.len();
    ok(
        &mut e,
        &format!(
            "operandi.passGroup.importCsv path:{{{}}} create:true",
            path.display()
        ),
    );
    assert_eq!(e.history.undo.len(), steps + 1);
    let group = e.scene.pass_group(g).unwrap();
    let px = ChannelAddr::item(a, "pos.X");
    let vis = ChannelAddr::item(a, "visible");
    let left = group.pass(pass(&e, g, "Left")).unwrap();
    assert_eq!(left.values[&px], "-9");
    let hidden = group.pass(pass(&e, g, "Hidden")).unwrap();
    assert!(hidden.values.is_empty(), "! cleared visible");
    let new = group.pass(pass(&e, g, "New")).unwrap();
    assert_eq!(
        (new.values[&px].as_str(), new.values[&vis].as_str()),
        ("4", "No")
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// #2009: a spreadsheet set to German saves semicolons and decimal
/// commas; Export CSV can write that too, and both read back.
#[test]
fn csv_reads_and_writes_semicolons_and_decimal_commas() {
    let (mut e, a, g) = scene();
    let dir = std::env::temp_dir().join(format!("operandi-pass-csv-de-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("looks.csv");
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Plain channel:{a}:pos.X value:0.25"),
    );
    ok(
        &mut e,
        &format!(
            "operandi.passGroup.exportCsv path:{{{}}} semicolon:true",
            path.display()
        ),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with('\u{feff}'),
        "a byte order mark for the spreadsheet"
    );
    assert!(text.contains("channel;label;Left;Hidden;Plain"), "{text}");
    assert!(text.contains(";-5;;0,25"), "decimal commas: {text}");
    // Typed in the spreadsheet: 0,5 for Left.
    std::fs::write(
        &path,
        format!("\u{feff}channel;label;Left;Hidden;Plain\n{a}:pos.X;x;0,5;~;\n"),
    )
    .unwrap();
    ok(
        &mut e,
        &format!("operandi.passGroup.importCsv path:{{{}}}", path.display()),
    );
    let px = ChannelAddr::item(a, "pos.X");
    let group = e.scene.pass_group(g).unwrap();
    assert_eq!(group.pass(pass(&e, g, "Left")).unwrap().values[&px], "0.5");
    assert_eq!(
        group.pass(pass(&e, g, "Plain")).unwrap().values[&px],
        "0.25"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// #2009: a CSV from another copy of the scene names items whose ids
/// differ; the label column (`Mesh › pos.X`) or `Mesh:pos.X` finds them
/// by name.
#[test]
fn csv_finds_a_channel_by_its_item_name_when_the_id_is_unknown() {
    let (mut e, a, g) = scene();
    let name = e.scene.item(a).unwrap().name.clone();
    let dir = std::env::temp_dir().join(format!("operandi-pass-csv-name-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("looks.csv");
    std::fs::write(
        &path,
        format!("channel,label,Left,Plain\n9999:pos.X,{name} › pos.X,7,\n{name}:pos.Y,,,3\n"),
    )
    .unwrap();
    ok(
        &mut e,
        &format!("operandi.passGroup.importCsv path:{{{}}}", path.display()),
    );
    let group = e.scene.pass_group(g).unwrap();
    let left = group.pass(pass(&e, g, "Left")).unwrap();
    assert_eq!(left.values[&ChannelAddr::item(a, "pos.X")], "7");
    let plain = group.pass(pass(&e, g, "Plain")).unwrap();
    assert_eq!(plain.values[&ChannelAddr::item(a, "pos.Y")], "3");
    assert!(
        group.channels.contains(&ChannelAddr::item(a, "pos.Y")),
        "pos.Y joined the group"
    );
    // An item that isn't there by id or by name is refused.
    std::fs::write(&path, "channel,label,Left\n9999:pos.X,Nowhere › pos.X,1\n").unwrap();
    assert!(
        line(
            &mut e,
            &format!("operandi.passGroup.importCsv path:{{{}}}", path.display())
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn every_item_channel_can_join_a_group_not_only_keyable_ones() {
    let (mut e, a, g) = scene();
    let names = render_passes::channel_names(&e.scene, channels::Target::Item(a));
    for c in ["visible", "pos.X", "label", "rotOrder"] {
        assert!(names.iter().any(|n| n == c), "{c} in {names:?}");
    }
    let carried: Vec<&String> = names
        .iter()
        .filter(|c| render_passes::carriable(&e.scene, &ChannelAddr::item(a, c)))
        .collect();
    assert!(carried.len() >= 10);
    for c in &carried {
        ok(
            &mut e,
            &format!("operandi.passGroup.addChannels group:{g} channels:{a}:{c}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Left channel:{a}:label value:{{Hello there}}"),
    );
    ok(&mut e, "operandi.pass.activate pass:Left");
    assert_eq!(
        render_passes::read(&e.scene, &ChannelAddr::item(a, "label")).as_deref(),
        Some("Hello there")
    );
}

// ------------------------------------------------------------ items (#188)

fn items(e: &Editor, g: u64) -> Vec<u64> {
    e.scene.pass_group(g).unwrap().items.clone()
}

#[test]
fn items_join_and_leave_a_pass_group_one_undo_step_each() {
    let (mut e, a, g) = scene();
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    let steps = e.history.undo.len();
    ok(
        &mut e,
        &format!("operandi.passGroup.addItems items:{a},{b}"),
    );
    assert_eq!(items(&e, g), [a, b]);
    assert_eq!(e.history.undo.len(), steps + 1);
    // Membership alone adds no channel.
    assert_eq!(e.scene.pass_group(g).unwrap().channels.len(), 2);
    // Adding again keeps one entry each; names work as well as ids.
    let name = e.scene.item(b).unwrap().name.clone();
    ok(
        &mut e,
        &format!("operandi.passGroup.addItems items:{{{name}}}"),
    );
    assert_eq!(items(&e, g), [a, b]);
    ok(&mut e, &format!("operandi.passGroup.removeItems items:{a}"));
    assert_eq!(items(&e, g), [b]);
    // Its channels stay unless asked.
    assert_eq!(e.scene.pass_group(g).unwrap().channels.len(), 2);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(items(&e, g), [a, b]);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(items(&e, g), [b]);
    // Nothing selected and nothing named: refused, nothing changes.
    e.scene.selection.item = None;
    e.scene.selection.also.clear();
    assert!(line(&mut e, "operandi.passGroup.addItems").is_err());
    assert!(line(&mut e, "operandi.passGroup.addItems items:99999").is_err());
    assert_eq!(items(&e, g), [b]);
    // The selection is the default.
    e.scene.selection.item = Some(a);
    ok(&mut e, "operandi.passGroup.addItems");
    assert_eq!(items(&e, g), [b, a]);
    ok(&mut e, "operandi.passGroup.removeItems all:true");
    assert!(items(&e, g).is_empty());
}

#[test]
fn removing_an_item_with_its_channels_puts_the_base_back() {
    let (mut e, a, g) = scene();
    ok(&mut e, &format!("operandi.passGroup.addItems items:{a}"));
    ok(&mut e, "operandi.pass.activate pass:Left");
    assert_eq!(x(&e, a), -5.);
    ok(
        &mut e,
        &format!("operandi.passGroup.removeItems items:{a} channels:true"),
    );
    let group = e.scene.pass_group(g).unwrap();
    assert!(group.items.is_empty() && group.channels.is_empty());
    assert!(group.passes.iter().all(|p| p.values.is_empty()));
    // The pass stays active; the channel it overrode is back at its base.
    assert_eq!(x(&e, a), 1.);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(x(&e, a), -5.);
    assert_eq!(items(&e, g), [a]);
}

#[test]
fn add_items_can_bring_channels_and_create_takes_items() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.passGroup.create name:Shots channels:{a}:pos.X items:{a}"),
    );
    let g = e.scene.current_pass_group().unwrap().id;
    assert_eq!(items(&e, g), [a]);
    ok(
        &mut e,
        &format!("operandi.passGroup.addItems items:{a} channels:visible,pos.X,noSuchChannel"),
    );
    // Known channels join once; unknown names are skipped.
    let chans: Vec<String> = e
        .scene
        .pass_group(g)
        .unwrap()
        .channels
        .iter()
        .map(|c| c.text())
        .collect();
    assert_eq!(chans, [format!("{a}:pos.X"), format!("{a}:visible")]);
}

#[test]
fn deleting_an_item_takes_it_out_of_pass_groups() {
    let (mut e, a, g) = scene();
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.passGroup.addItems items:{a},{b}"),
    );
    e.scene.selection.item = Some(b);
    ok(&mut e, &format!("item.delete item:{b}"));
    assert_eq!(items(&e, g), [a]);
}

#[test]
fn passes_from_items_fill_and_use_the_group_items() {
    let mut e = Editor::default();
    let mut ids = Vec::new();
    for _ in 0..2 {
        e.dispatch(Command::NewMesh).unwrap();
        ids.push(e.scene.active().unwrap().id);
    }
    ok(
        &mut e,
        &format!("operandi.pass.fromItems items:{},{}", ids[0], ids[1]),
    );
    let g = e.scene.current_pass_group().unwrap().id;
    assert_eq!(items(&e, g), ids);
    // Nothing selected: the group's own items are used.
    e.scene.selection.item = None;
    e.scene.selection.also.clear();
    ok(&mut e, "operandi.pass.fromItems");
    assert_eq!(e.scene.pass_group(g).unwrap().passes.len(), 2);
}

#[test]
fn pass_items_save_and_reopen_at_version_78() {
    let (mut e, a, _) = scene();
    let bytes = persistence::encode(&e.scene).unwrap();
    // No items: the older number stays.
    assert!(version(&bytes) < 78);
    ok(&mut e, &format!("operandi.passGroup.addItems items:{a}"));
    let bytes = persistence::encode(&e.scene).unwrap();
    assert_eq!(version(&bytes), 78);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.render_passes, e.scene.render_passes);
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 77.into();
    assert!(persistence::decode(&serde_json::to_vec(&doc).unwrap()).is_err());
}
