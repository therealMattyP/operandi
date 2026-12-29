//! Reading an archive in a helper process, so a damaged file that crashes
//! the C++ library ends the helper, not the program with someone's scene.
//!
//! The helper is the program itself, started again with [`READ_ARG`] and
//! the file (as API 4 kit workers are): nothing extra to ship. A program
//! turns this on by calling [`serve_if_asked`] first thing in `main`; until
//! then (tests, tools) [`read_watched`] reads in its own process.
//!
//! The helper writes [`HEADER`], then one record per node and mesh as it
//! reads them, then [`DONE`] or [`FAILED`]. An end without either means it
//! crashed. What arrives is checked, since a damaged file may have
//! scrambled the helper before it stopped.
use crate::{Archive, Mesh, Node, Sink, read, read_into};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// First argument of a program started as the helper.
const READ_ARG: &str = "--read-alembic";
/// Starts the helper's output; the digit changes with the records' layout.
const HEADER: &[u8; 8] = b"OPABC-1\n";

const NODE: u8 = b'N';
const MESH: u8 = b'M';
const DONE: u8 = b'D';
const FAILED: u8 = b'F';

/// The helper's exit code after a crash. It leaves by itself, so the
/// system shows no "quit unexpectedly" window for it.
const CRASHED: i32 = 70;

/// How often a running read looks whether it should stop.
const LOOK_EVERY: Duration = Duration::from_millis(20);

/// Bytes moved at a time. Memory is only taken for bytes that arrived, so
/// a scrambled length can't ask for all of it at once.
const PIECE: usize = 1 << 20;

const DAMAGED: &str = "its reader stopped working on it, so the file is probably damaged";

/// This program, once it is known to answer [`READ_ARG`].
static HELPER: OnceLock<PathBuf> = OnceLock::new();

/// Call first thing in `main`. When this process was started to read an
/// archive it does that and exits; otherwise later [`read_watched`] calls
/// use a helper process.
pub fn serve_if_asked() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == READ_ARG) {
        let served = args.next().ok_or(io::ErrorKind::InvalidInput.into());
        let served = served.and_then(|path| serve(Path::new(&path)));
        std::process::exit(i32::from(served.is_err()));
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = HELPER.set(exe);
    }
}

/// Every transform node and mesh in the archive at `path`, read in a helper
/// process when this program has one ([`serve_if_asked`]). `stop` is asked
/// now and then; the read fails soon after it says true.
pub fn read_watched(path: &Path, stop: &dyn Fn() -> bool) -> Result<Archive, String> {
    match HELPER.get() {
        Some(program) => read_in(program, path, stop),
        None => read(path),
    }
}

/// [`read_watched`] with `program` as the helper; it must call
/// [`serve_if_asked`]. Reads in this process when `program` can't be
/// started at all: a good file still opens.
pub fn read_in(program: &Path, path: &Path, stop: &dyn Fn() -> bool) -> Result<Archive, String> {
    let mut command = Command::new(program);
    command
        .arg(READ_ARG)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    no_console_window(&mut command);
    let Ok(mut child) = command.spawn() else {
        return read(path);
    };
    let output = child.stdout.take().expect("stdout is piped");
    let result = std::thread::scope(|scope| {
        let (send, received) = mpsc::channel();
        scope.spawn(move || send.send(receive(&mut BufReader::with_capacity(PIECE, output))));
        loop {
            match received.recv_timeout(LOOK_EVERY) {
                Ok(result) => break result,
                Err(RecvTimeoutError::Disconnected) => break Err(DAMAGED.into()),
                Err(RecvTimeoutError::Timeout) if stop() => {
                    // Ends the output too, so the thread above finishes.
                    let _ = child.kill();
                    break Err("stopped".into());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    });
    // It has nothing left to say; one still writing after a bad record
    // would wait forever.
    let _ = child.kill();
    let _ = child.wait();
    result
}

/// Win32 gives a console program started by one without a console a window
/// of its own; this keeps it away.
fn no_console_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// The helper's side: the archive at `path` to standard output.
fn serve(path: &Path) -> io::Result<()> {
    // SAFETY: only sets what this process does when it crashes; it runs
    // nothing but this read.
    unsafe { crate::oa_exit_on_crash(CRASHED) };
    let mut output = Output {
        to: BufWriter::with_capacity(PIECE, io::stdout().lock()),
        result: Ok(()),
    };
    output.to.write_all(HEADER)?;
    output.to.flush()?;
    let read = read_into(path, &mut output);
    output.result?;
    match read {
        Ok(()) => output.to.write_all(&[DONE])?,
        Err(why) => {
            output.to.write_all(&[FAILED])?;
            write_text(&mut output.to, &why)?;
        }
    }
    output.to.flush()
}

/// Writes records as the library hands them over, keeping the first error.
struct Output<W: Write> {
    to: W,
    result: io::Result<()>,
}

impl<W: Write> Sink for Output<W> {
    fn node(&mut self, node: Node) {
        if self.result.is_ok() {
            self.result = write_node(&mut self.to, &node);
        }
    }
    fn mesh(&mut self, mesh: Mesh) {
        if self.result.is_ok() {
            self.result = write_mesh(&mut self.to, &mesh);
        }
    }
}

fn write_len(to: &mut impl Write, n: usize) -> io::Result<()> {
    to.write_all(&(n as u64).to_le_bytes())
}

fn write_text(to: &mut impl Write, text: &str) -> io::Result<()> {
    write_len(to, text.len())?;
    to.write_all(text.as_bytes())
}

/// An index as a number, none as the highest one.
fn write_index(to: &mut impl Write, index: Option<usize>) -> io::Result<()> {
    write_len(to, index.unwrap_or(usize::MAX))
}

fn write_node(to: &mut impl Write, node: &Node) -> io::Result<()> {
    to.write_all(&[NODE])?;
    write_text(to, &node.name)?;
    write_index(to, node.parent)?;
    write_numbers(to, &node.matrix, f64::to_le_bytes)?;
    to.write_all(&[u8::from(node.inherits)])
}

fn write_mesh(to: &mut impl Write, mesh: &Mesh) -> io::Result<()> {
    to.write_all(&[MESH])?;
    write_text(to, &mesh.name)?;
    write_index(to, mesh.node)?;
    write_len(to, mesh.points.len())?;
    write_numbers(to, mesh.points.as_flattened(), f64::to_le_bytes)?;
    write_len(to, mesh.face_counts.len())?;
    write_numbers(to, &mesh.face_counts, i32::to_le_bytes)?;
    write_len(to, mesh.indices.len())?;
    write_numbers(to, &mesh.indices, i32::to_le_bytes)?;
    // One per corner when there are any, so their number isn't written.
    to.write_all(&[u8::from(mesh.uvs.is_some())])?;
    if let Some(uvs) = &mesh.uvs {
        write_numbers(to, uvs.as_flattened(), f32::to_le_bytes)?;
    }
    to.write_all(&[u8::from(mesh.normals.is_some())])?;
    if let Some(normals) = &mesh.normals {
        write_numbers(to, normals.as_flattened(), f32::to_le_bytes)?;
    }
    Ok(())
}

fn write_numbers<T: Copy, const N: usize>(
    to: &mut impl Write,
    values: &[T],
    bytes: fn(T) -> [u8; N],
) -> io::Result<()> {
    let mut piece = Vec::with_capacity(PIECE.min(values.len() * N));
    for part in values.chunks(PIECE / N) {
        piece.clear();
        piece.extend(part.iter().flat_map(|&v| bytes(v)));
        to.write_all(&piece)?;
    }
    Ok(())
}

/// The program's side: everything the helper sends, or why it failed.
fn receive(from: &mut impl Read) -> Result<Archive, String> {
    let mut header = [0; HEADER.len()];
    if from.read_exact(&mut header).is_err() || header != *HEADER {
        return Err(
            "Operandi couldn't start its Alembic reader; restart Operandi and try again".into(),
        );
    }
    let mut archive = Archive::default();
    loop {
        match next(from, &mut archive) {
            Ok(None) => {}
            Ok(Some(result)) => return result.map(|()| archive),
            Err(_) => return Err(DAMAGED.into()),
        }
    }
}

/// Adds one record to `archive`; `Some` at the end of them.
fn next(from: &mut impl Read, archive: &mut Archive) -> io::Result<Option<Result<(), String>>> {
    match read_byte(from)? {
        NODE => {
            let node = read_node(from, archive.nodes.len())?;
            archive.nodes.push(node);
        }
        MESH => {
            let mesh = read_mesh(from, archive.nodes.len())?;
            archive.meshes.push(mesh);
        }
        DONE => return Ok(Some(Ok(()))),
        FAILED => return Ok(Some(Err(read_text(from)?))),
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    Ok(None)
}

fn read_byte(from: &mut impl Read) -> io::Result<u8> {
    let mut byte = [0];
    from.read_exact(&mut byte)?;
    Ok(byte[0])
}

fn read_len(from: &mut impl Read) -> io::Result<usize> {
    let mut bytes = [0; 8];
    from.read_exact(&mut bytes)?;
    usize::try_from(u64::from_le_bytes(bytes)).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn read_text(from: &mut impl Read) -> io::Result<String> {
    let length = read_len(from)?;
    let bytes = read_numbers(from, length, |[b]: [u8; 1]| b)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The index of one of the `nodes` before this record, or none.
fn read_index(from: &mut impl Read, nodes: usize) -> io::Result<Option<usize>> {
    match read_len(from)? {
        usize::MAX => Ok(None),
        i if i < nodes => Ok(Some(i)),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

fn read_node(from: &mut impl Read, nodes: usize) -> io::Result<Node> {
    let name = read_text(from)?;
    let parent = read_index(from, nodes)?;
    let matrix = read_numbers(from, 16, f64::from_le_bytes)?;
    Ok(Node {
        name,
        parent,
        matrix: matrix.try_into().expect("sixteen numbers"),
        inherits: read_byte(from)? != 0,
    })
}

fn read_mesh(from: &mut impl Read, nodes: usize) -> io::Result<Mesh> {
    let name = read_text(from)?;
    let node = read_index(from, nodes)?;
    let count = read_len(from)?;
    let points = read_rows(from, count, f64::from_le_bytes)?;
    let count = read_len(from)?;
    let face_counts = read_numbers(from, count, i32::from_le_bytes)?;
    let corners = read_len(from)?;
    let indices = read_numbers(from, corners, i32::from_le_bytes)?;
    let uvs = match read_byte(from)? {
        0 => None,
        _ => Some(read_rows(from, corners, f32::from_le_bytes)?),
    };
    let normals = match read_byte(from)? {
        0 => None,
        _ => Some(read_rows(from, corners, f32::from_le_bytes)?),
    };
    Ok(Mesh {
        name,
        points,
        face_counts,
        indices,
        uvs,
        normals,
        node,
    })
}

/// `count` numbers of `N` bytes each.
fn read_numbers<T, const N: usize>(
    from: &mut impl Read,
    count: usize,
    number: fn([u8; N]) -> T,
) -> io::Result<Vec<T>> {
    let mut out = Vec::new();
    let mut piece = vec![0; PIECE.min(count.saturating_mul(N))];
    while out.len() < count {
        let now = (PIECE / N).min(count - out.len());
        let bytes = &mut piece[..now * N];
        from.read_exact(bytes)?;
        out.extend(bytes.as_chunks::<N>().0.iter().map(|b| number(*b)));
    }
    Ok(out)
}

/// `count` points, UVs or normals: `K` numbers of `N` bytes each.
fn read_rows<T: Copy, const N: usize, const K: usize>(
    from: &mut impl Read,
    count: usize,
    number: fn([u8; N]) -> T,
) -> io::Result<Vec<[T; K]>> {
    let numbers = count
        .checked_mul(K)
        .ok_or(io::Error::from(io::ErrorKind::InvalidData))?;
    let flat = read_numbers(from, numbers, number)?;
    Ok(flat.as_chunks::<K>().0.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records() -> (Archive, Vec<u8>) {
        let mut matrix = [0.; 16];
        matrix[12] = 2.5;
        let archive = Archive {
            nodes: vec![Node {
                name: "Größe".into(),
                parent: None,
                matrix,
                inherits: true,
            }],
            meshes: vec![Mesh {
                name: "Tri".into(),
                points: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                face_counts: vec![3],
                indices: vec![0, 1, 2],
                uvs: Some(vec![[0., 0.], [1., 0.], [0., 1.]]),
                normals: Some(vec![[0., 0., 1.]; 3]),
                node: Some(0),
            }],
        };
        let mut bytes = HEADER.to_vec();
        write_node(&mut bytes, &archive.nodes[0]).unwrap();
        write_mesh(&mut bytes, &archive.meshes[0]).unwrap();
        (archive, bytes)
    }

    #[test]
    fn records_arrive_as_they_were_sent() {
        let (archive, mut bytes) = records();
        bytes.push(DONE);
        assert_eq!(receive(&mut &bytes[..]), Ok(archive));
    }

    /// A helper that crashed: its output ends anywhere, never with "done".
    #[test]
    fn output_cut_short_is_an_error_at_every_byte() {
        let (_, bytes) = records();
        for end in 0..=bytes.len() {
            assert!(receive(&mut &bytes[..end]).is_err(), "cut at {end}");
        }
    }

    #[test]
    fn scrambled_lengths_and_indices_are_errors() {
        let mut long_name = HEADER.to_vec();
        long_name.push(NODE);
        write_len(&mut long_name, usize::MAX / 2).unwrap();
        assert!(receive(&mut &long_name[..]).is_err());
        // A mesh under a node that never came.
        let mesh = Mesh {
            node: Some(0),
            ..Default::default()
        };
        let mut lost = HEADER.to_vec();
        write_mesh(&mut lost, &mesh).unwrap();
        lost.push(DONE);
        assert!(receive(&mut &lost[..]).is_err());
    }
}
