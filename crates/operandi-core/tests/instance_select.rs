//! Select Source of Instance / Select Instances (instance-select spec
//! IS-01..IS-24). Acceptance criteria:
//!
//! 1. Source: instances become their source, once; non-instances stay and
//!    come first (IS-11, IS-12).
//! 2. Source is refused with no instance selected (IS-10).
//! 3. Instances: a source gives all its instances in creation order, in
//!    source order; everything else is dropped; an instance alone gives
//!    nothing (IS-20..22).
//! 4. Both work in a component mode and leave the mode (IS-13, IS-23).
//! 5. The named forms and mode:add (IS-14, IS-24).
use operandi_core::*;

struct Fixture {
    e: Editor,
    s: u64,
    i1: u64,
    i2: u64,
    j: u64,
    m: u64,
    s2: u64,
    k: u64,
}

fn mesh(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.selection.item.unwrap()
}

fn fixture() -> Fixture {
    let mut e = Editor::default();
    let (s, i1, i2, j, m, s2, k) = (
        mesh(&mut e),
        mesh(&mut e),
        mesh(&mut e),
        mesh(&mut e),
        mesh(&mut e),
        mesh(&mut e),
        mesh(&mut e),
    );
    // J was instanced from I1, so it links straight to S (IS-03).
    for (id, of) in [(i1, s), (i2, s), (j, s), (k, s2)] {
        e.scene.item_mut(id).unwrap().instance_of = Some(of);
    }
    Fixture {
        e,
        s,
        i1,
        i2,
        j,
        m,
        s2,
        k,
    }
}

/// Picks `ids` in that order (the last is the primary item).
fn select(e: &mut Editor, ids: &[u64]) {
    let mut order = ids.to_vec();
    order.rotate_right(1);
    e.dispatch(Command::SelectItems(order)).unwrap();
}

fn picked(e: &Editor) -> Vec<u64> {
    e.scene.picked_items()
}

fn run(e: &mut Editor, line: &str) -> Result<()> {
    command_line::run_line(e, line)
        .expect("headless")
        .map(|_| ())
}

#[test]
fn source_replaces_instances_once_and_keeps_others_first() {
    let mut f = fixture();
    for (pick, want) in [
        (vec![f.i1], vec![f.s]),
        (vec![f.i1, f.i2], vec![f.s]),
        (vec![f.j], vec![f.s]),
        (vec![f.i1, f.m], vec![f.m, f.s]),
        (vec![f.i1, f.s], vec![f.s]),
        (vec![f.i1, f.k], vec![f.s, f.s2]),
    ] {
        select(&mut f.e, &pick);
        run(&mut f.e, "select.itemSourceSelected").unwrap();
        let got = picked(&f.e);
        assert_eq!(got, want, "{pick:?}");
    }
}

#[test]
fn source_needs_an_instance() {
    let mut f = fixture();
    select(&mut f.e, &[f.m, f.s]);
    assert!(!instance_select::can_select_source(&f.e.scene));
    assert!(run(&mut f.e, "select.itemSourceSelected").is_err());
    assert_eq!(f.e.scene.selected_items().len(), 2, "selection untouched");
    f.e.dispatch(Command::SelectItem(None)).unwrap();
    assert!(!instance_select::can_select_source(&f.e.scene));
}

#[test]
fn instances_of_sources_in_order() {
    let mut f = fixture();
    select(&mut f.e, &[f.s, f.m]);
    run(&mut f.e, "select.itemInstances").unwrap();
    assert_eq!(f.e.scene.selected_items().len(), 3);
    assert_eq!(picked(&f.e).len(), 3);
    for id in [f.i1, f.i2, f.j] {
        assert!(f.e.scene.selected_items().contains(&id));
    }
    select(&mut f.e, &[f.s2, f.s]);
    run(&mut f.e, "select.itemInstances").unwrap();
    assert_eq!(picked(&f.e), vec![f.k, f.i1, f.i2, f.j]);
    // IS-21: an instance among sources is dropped.
    select(&mut f.e, &[f.i1, f.s2]);
    run(&mut f.e, "select.itemInstances").unwrap();
    assert_eq!(picked(&f.e), vec![f.k]);
}

#[test]
fn an_instance_alone_reaches_no_siblings() {
    let mut f = fixture();
    for pick in [vec![f.i1], vec![f.i1, f.i2], vec![f.m]] {
        select(&mut f.e, &pick);
        assert!(!instance_select::can_select_instances(&f.e.scene));
        assert!(run(&mut f.e, "select.itemInstances").is_err());
    }
    select(&mut f.e, &[f.s]);
    assert!(instance_select::can_select_instances(&f.e.scene));
}

#[test]
fn works_in_a_component_mode_and_keeps_it() {
    let mut f = fixture();
    f.e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    select(&mut f.e, &[f.i1]);
    run(&mut f.e, "select.itemSourceSelected").unwrap();
    assert_eq!(f.e.scene.selected_items(), vec![f.s]);
    assert_eq!(f.e.scene.selection.mode, Mode::Polygon);
    run(&mut f.e, "select.itemInstances").unwrap();
    assert_eq!(f.e.scene.selected_items().len(), 3);
    assert_eq!(f.e.scene.selection.mode, Mode::Polygon);
}

#[test]
fn named_forms_and_add_mode() {
    let mut f = fixture();
    select(&mut f.e, &[f.m]);
    run(&mut f.e, &format!("select.itemSource item:{}", f.i1)).unwrap();
    assert_eq!(f.e.scene.selected_items(), vec![f.s]);
    select(&mut f.e, &[f.m]);
    run(
        &mut f.e,
        &format!("select.itemSource item:{} mode:add", f.i1),
    )
    .unwrap();
    assert_eq!(picked(&f.e).len(), 2);
    assert!(f.e.scene.selected_items().contains(&f.m));
    assert!(run(&mut f.e, &format!("select.itemSource item:{}", f.m)).is_err());
    select(&mut f.e, &[f.m]);
    run(&mut f.e, &format!("select.itemInstances item:{}", f.s)).unwrap();
    assert_eq!(f.e.scene.selected_items().len(), 3);
    select(&mut f.e, &[f.m]);
    run(
        &mut f.e,
        &format!("select.itemInstances item:{} mode:add", f.s),
    )
    .unwrap();
    assert_eq!(f.e.scene.selected_items().len(), 4);
}
