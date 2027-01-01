//! Choosing the UV Checker's picture (UVC-05..18).
use super::*;
use crate::tests::box_app;

fn shown(a: &Operandi) -> (bool, Picture) {
    let d = &a.display.settings.drawing;
    (d.checker, d.checker_picture)
}

/// UVC-11, 16: picking one shows it at once; off and on keeps it.
#[test]
fn picking_a_picture_shows_it_and_the_switch_keeps_it() {
    let mut a = box_app();
    assert_eq!(shown(&a), (false, Picture::default()));
    a.execute("operandi.view3d.checkerImage name:arrows");
    let arrows = Picture::named("arrows").unwrap();
    assert_eq!(shown(&a), (true, arrows));
    a.execute("operandi.view3d.showChecker false");
    assert_eq!(shown(&a), (false, arrows));
    a.execute("operandi.view3d.showChecker true");
    assert_eq!(shown(&a), (true, arrows));
    a.execute("operandi.view3d.checkerImage ?");
    assert_eq!(a.status, "name:arrows");
}

/// UVC-18: any picture file; what isn't one changes nothing and says so.
#[test]
fn a_file_of_ones_own() {
    let mut a = box_app();
    let dir = std::env::temp_dir().join(format!("operandi checker {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mine, text) = (dir.join("my check.png"), dir.join("notes.png"));
    image::RgbImage::from_pixel(8, 8, image::Rgb([10, 200, 10]))
        .save(&mine)
        .unwrap();
    std::fs::write(&text, "not a picture").unwrap();
    for bad in [&text, &dir.join("nowhere.png")] {
        a.execute(&format!(
            "{COMMAND} name:custom image:{{{}}}",
            bad.display()
        ));
        assert!(a.status.starts_with("Not a picture"), "{}", a.status);
        assert_eq!(shown(&a), (false, Picture::default()));
    }
    a.execute(&format!(
        "{COMMAND} name:custom image:{{{}}}",
        mine.display()
    ));
    assert_eq!(shown(&a), (true, Picture::file(&mine)));
    a.execute(&format!("{COMMAND} ?"));
    assert_eq!(
        a.status,
        format!("name:custom image:{{{}}}", mine.display())
    );
    std::fs::remove_dir_all(dir).ok();
    a.execute(&format!("{COMMAND} name:nope"));
    assert!(
        a.status.starts_with("No checker image nope"),
        "{}",
        a.status
    );
}

/// The rows run the command (UIC-164), which is registered.
#[test]
fn the_rows_run_the_command() {
    let mut values = Values::default();
    fill(&mut values, Picture::named("lines").unwrap());
    assert_eq!(
        line(&values, key::CHECKER_IMAGE).as_deref(),
        Some("operandi.view3d.checkerImage name:lines")
    );
    assert_eq!(line(&values, key::CHECKER_FILE), None);
    values.set(key::CHECKER_IMAGE, Value::Choice(CUSTOM));
    let ask = "operandi.view3d.checkerImage name:custom";
    assert_eq!(line(&values, key::CHECKER_IMAGE).as_deref(), Some(ask));
    assert_eq!(line(&values, key::CHECKER_LOAD).as_deref(), Some(ask));
    assert!(operandi_core::command_registry::find_line(ask).is_some());
}
