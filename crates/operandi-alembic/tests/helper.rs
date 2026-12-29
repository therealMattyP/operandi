//! Reading in a helper process: a good file comes out the same, and a file
//! that crashes the C++ library is an error here instead of the end of
//! this program.
use operandi_alembic::{Mesh, Node, read, read_in, write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const HELPER: &str = env!("CARGO_BIN_EXE_operandi-alembic-read");

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-abc-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A node over a mesh of 9 quads with UVs and normals.
fn write_sample(path: &Path) {
    let mut matrix = [0.; 16];
    for i in 0..4 {
        matrix[i * 5] = 1.;
    }
    let node = Node {
        name: "Part".into(),
        parent: None,
        matrix,
        inherits: true,
    };
    let point = |i: usize| {
        [
            (i % 4) as f64,
            (i / 4) as f64,
            ((i / 4 + i) % 2) as f64 * 0.25,
        ]
    };
    let quad = |i: i32| {
        let a = i / 3 * 4 + i % 3;
        [a, a + 1, a + 5, a + 4]
    };
    let mesh = Mesh {
        name: "Grid".into(),
        points: (0..16).map(point).collect(),
        face_counts: vec![4; 9],
        indices: (0..9).flat_map(quad).collect(),
        uvs: Some((0..36).map(|i| [i as f32 * 0.1, 0.5]).collect()),
        normals: Some(vec![[0., 0., 1.]; 36]),
        node: Some(0),
    };
    write(path, &[node], &[mesh]).unwrap();
}

#[test]
fn a_good_file_reads_the_same_in_the_helper() {
    let path = folder("good").join("Größe 1.abc");
    write_sample(&path);
    let here = read(&path).unwrap();
    assert_eq!(here.meshes[0].indices.len(), 36);
    assert_eq!(read_in(Path::new(HELPER), &path, &|| false), Ok(here));
}

#[test]
fn a_file_the_library_refuses_says_why() {
    let path = folder("refused").join("text.abc");
    std::fs::write(&path, b"not an archive").unwrap();
    let why = read(&path).unwrap_err();
    assert_eq!(read_in(Path::new(HELPER), &path, &|| false), Err(why));
}

#[test]
fn a_crash_in_the_helper_is_an_error_here() {
    let path = folder("crash").join("crash-on-purpose.abc");
    write_sample(&path);
    let why = read_in(Path::new(HELPER), &path, &|| false).unwrap_err();
    assert!(why.contains("probably damaged"), "{why}");
}

#[test]
fn a_read_told_to_stop_ends_soon() {
    let path = folder("stop").join("hang-on-purpose.abc");
    let started = Instant::now();
    assert!(read_in(Path::new(HELPER), &path, &|| true).is_err());
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_helper_that_cannot_start_leaves_the_read_to_this_program() {
    let path = folder("missing").join("good.abc");
    write_sample(&path);
    let missing = Path::new("/nowhere/operandi");
    assert_eq!(read_in(missing, &path, &|| false), read(&path));
}
