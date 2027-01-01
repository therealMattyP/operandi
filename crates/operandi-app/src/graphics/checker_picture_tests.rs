//! The Checker's pictures (UVC-05..18): choosing, keeping and reading them.
use super::*;

/// UVC-16, 17: kept by key or path, and an unknown key is Numbered.
#[test]
fn pictures_save_by_key_and_path() {
    let arrows = Picture::named("Arrows").unwrap();
    assert_eq!(serde_json::to_string(&arrows).unwrap(), "\"arrows\"");
    let file = Picture::file(Path::new("/no/such/check.png"));
    for p in [arrows, file, Picture::default()] {
        let saved = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Picture>(&saved).unwrap(), p);
    }
    let unknown = serde_json::from_str::<Picture>("\"no-such\"").unwrap();
    assert_eq!(unknown, Picture::default());
}

/// A file that isn't there shows Numbered instead of nothing.
#[test]
fn a_missing_file_shows_numbered() {
    let p = Picture::file(Path::new("/no/such/check-2.png"));
    assert!(p.missing());
    assert_eq!(p.shader_code(), Picture::default().shader_code());
}

/// Each built-in differs from the others, and its smallest size is its
/// average colour.
#[test]
fn every_built_in_is_a_picture_of_its_own() {
    let all: Vec<_> = (0..BUILT_IN.len() as u8)
        .map(|i| Picture::BuiltIn(i).pixels().unwrap())
        .collect();
    for (i, a) in all.iter().enumerate() {
        assert_eq!(a.levels.len(), LEVELS as usize);
        assert_eq!(a.levels.last().unwrap().len(), 1);
        for b in &all[i + 1..] {
            assert!(a.levels[0] != b.levels[0]);
        }
    }
}

/// UVC-18: a file fills the tile the right way up, whatever its shape.
#[test]
fn a_file_fills_the_tile() {
    let dir = std::env::temp_dir().join(format!("operandi-checker-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("wide.png");
    // Twice as wide as high: red above blue.
    image::RgbImage::from_fn(4, 2, |_, y| {
        image::Rgb([[200, 0, 0], [0, 0, 200]][y as usize])
    })
    .save(&path)
    .unwrap();
    let pixels = Picture::file(&path).pixels().unwrap();
    std::fs::remove_dir_all(dir).ok();
    let top = &pixels.levels[0];
    assert_eq!(top[0], [200, 0, 0, 255]);
    assert_eq!(top[SIZE as usize - 1], [200, 0, 0, 255]);
    assert_eq!(*top.last().unwrap(), [0, 0, 200, 255]);
}

/// A view's picture keeps its place while it is drawn; the one unused
/// longest gives way.
#[test]
fn the_longest_unused_picture_gives_way() {
    let mut slots = Slots::default();
    let p = |i| Picture::File(1000 + i);
    let first: Vec<usize> = (0..SLOTS as u32).map(|i| slots.take(p(i))).collect();
    assert_eq!(first, [0, 1, 2, 3]);
    assert_eq!(slots.take(p(0)), 0);
    assert_eq!(slots.take(p(99)), 1);
    assert_eq!(slots.take(p(0)), 0);
}
