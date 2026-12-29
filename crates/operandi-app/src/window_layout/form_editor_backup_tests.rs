//! Export All Forms / Import Forms (Jason, 2026-12-22;
//! form_editor_backup.rs): every form the user changed or made in one
//! file, and back.
use crate::form::command_form::Form;
use crate::form_editor::backup::read_forms_file;
use crate::layouts_tests::{data_root, frames, launch};
use crate::*;
use std::path::Path;

fn app(root: &Path) -> Operandi {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    a.load_form_groups();
    frames(&mut a, &ctx, 1);
    a
}

fn form(a: &Operandi, id: &str) -> Form {
    a.forms.get(id).cloned().unwrap()
}

/// A new form, an edited shipped tab (a button inside a row) and a group
/// go out in one file and come back after they're all gone.
#[test]
fn export_all_then_import_brings_everything_back() {
    let root = data_root();
    let mut a = app(&root);
    let file = root.join("backup").join("mine.json");
    a.execute(&format!(
        "operandi.form.exportAll filename:{}",
        file.display()
    ));
    assert!(a.status.contains("nothing to export"), "{}", a.status);
    a.execute("operandi.form.newGroup {My Stuff}");
    a.execute("operandi.form.new id:toolbox.mine label:Mine group:{My Stuff}");
    a.execute("operandi.form.add line:Cube form:toolbox.mine");
    a.execute("operandi.form.set attr:label value:Box index:0 form:toolbox.create#1");
    a.execute(&format!(
        "operandi.form.exportAll filename:{}",
        file.display()
    ));
    assert!(a.status.starts_with("Exported 2 forms"), "{}", a.status);
    let saved = read_forms_file(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let ids: Vec<&str> = saved.forms.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["toolbox.create", "toolbox.mine"]);
    assert!(saved.groups.iter().any(|g| g.name == "My Stuff"));

    // Everything goes: the new form deleted, the tab reverted, the group
    // emptied out of the groups file.
    a.execute("operandi.form.revert toolbox.mine");
    a.execute("operandi.form.revert toolbox.create");
    a.form_editor.groups.clear();
    assert!(a.forms.get("toolbox.mine").is_none());
    assert_eq!(form(&a, "toolbox.create#1").controls[0].label, "Cube");

    a.execute(&format!(
        "operandi.form.importAll filename:{}",
        file.display()
    ));
    assert!(a.status.starts_with("Imported 2 forms"), "{}", a.status);
    assert_eq!(form(&a, "toolbox.create#1").controls[0].label, "Box");
    assert_eq!(form(&a, "toolbox.mine").controls.len(), 1);
    assert_eq!(a.form_group("toolbox.mine"), "My Stuff");
}

/// A form the user changed again since the export: the import asks, and
/// Keep Mine or Replace decide.
#[test]
fn import_asks_before_replacing_the_users_own_copies() {
    let root = data_root();
    let mut a = app(&root);
    let file = root.join("forms.json");
    a.execute("operandi.form.set attr:label value:Box index:0 form:toolbox.create#1");
    a.execute(&format!(
        "operandi.form.exportAll filename:{}",
        file.display()
    ));
    a.execute("operandi.form.set attr:label value:Crate index:0 form:toolbox.create#1");
    let line = format!("operandi.form.importAll filename:{}", file.display());
    a.execute(&line);
    let pending = a.form_editor.import.clone().expect("asks first");
    assert_eq!(pending.clashes, ["toolbox.create"]);
    assert_eq!(
        form(&a, "toolbox.create#1").controls[0].label,
        "Crate",
        "nothing yet"
    );
    a.form_editor.import = None;
    a.execute(&format!("{line} onClash:keep"));
    assert_eq!(form(&a, "toolbox.create#1").controls[0].label, "Crate");
    assert!(a.status.contains("kept 1 of yours"), "{}", a.status);
    a.execute(&format!("{line} onClash:replace"));
    assert_eq!(form(&a, "toolbox.create#1").controls[0].label, "Box");
    // The same file again: nothing differs, so no question.
    a.execute(&line);
    assert!(a.form_editor.import.is_none());
}

/// Another JSON file (a single saved form) isn't read as a forms file.
#[test]
fn other_files_are_refused() {
    let root = data_root();
    let mut a = app(&root);
    let single = root.join("menu.help.json");
    a.execute(&format!(
        "operandi.form.export form:menu.help filename:{}",
        single.display()
    ));
    a.execute(&format!(
        "operandi.form.importAll filename:{}",
        single.display()
    ));
    assert!(
        a.status.contains("not a file saved with Export All Forms"),
        "{}",
        a.status
    );
    assert!(read_forms_file(r#"{"kind":"other","version":1,"forms":[]}"#).is_err());
}

/// Custom icon files inside a row travel in the file too.
#[test]
fn icons_inside_rows_are_carried() {
    let root = data_root();
    let a = app(&root);
    let picture = root.join("pic.png");
    std::fs::write(&picture, b"not really a png").unwrap();
    let mut tab = form(&a, "toolbox.create");
    if let Some(crate::form::command_form::FormRef::Inline(row)) = &mut tab.controls[1].form {
        row.controls[0].icon_file = Some(picture.display().to_string());
    }
    let mut forms = vec![tab];
    let icons = crate::form_icons::embed_icons(&mut forms);
    assert_eq!(icons.len(), 1);
    let row = crate::form::inline_path::walk(&forms[0], &[1]).unwrap();
    assert_eq!(
        row.controls[0].icon_file.as_deref(),
        Some("embedded:pic.png")
    );
}
