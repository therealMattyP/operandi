//! Worker protocol 2: the messages between Operandi and a kit's process.
//!
//! Both ways, a message is a small JSON header and a packet of bytes (often
//! empty). Two conversations share the pipe: callbacks (one request, one
//! reply) and the running job, whose calls into Operandi go the other way.
//! There is at most one of each at a time and the pipe keeps the order, so
//! neither needs an id.
use operandi_kit_api::fixture::{Request, Response};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::io::{self, Read, Write};

/// The header is bounded separately from the packet.
pub(crate) const MAX_FRAME_BYTES: usize = 1024 * 1024;
/// How much of a packet is read at a time: a size in a damaged stream can't
/// make either side reserve memory for bytes that never come.
const CHUNK_BYTES: u64 = 1024 * 1024;

/// Operandi to the kit.
#[derive(Deserialize, Serialize)]
#[serde(tag = "message", content = "data", rename_all = "snake_case")]
pub(crate) enum ToKit {
    /// A callback; the packet is its bulk input.
    Callback(Box<Request>),
    /// Run a job; the packet says what.
    Job,
    /// The answer to the job's last call.
    Answer,
    /// Stop the job.
    Cancel,
}

/// The kit to Operandi.
#[derive(Deserialize, Serialize)]
#[serde(tag = "message", content = "data", rename_all = "snake_case")]
pub(crate) enum Message {
    Ready(Abilities),
    /// A callback's reply; the packet is its bulk output.
    Reply(Box<Response>),
    Failed(String),
    /// The kit's function said no to this one call, with a sentence for the
    /// person. The kit itself is fine and takes the next call.
    Refused(String),
    /// The running job calls Operandi and waits for `ToKit::Answer`.
    Call,
    /// What the job answers, before it ends.
    JobAnswer,
    /// The job ended; the packet is the error that ended it, if any.
    /// `canceled`: it wants what it did undone.
    JobDone {
        ok: bool,
        canceled: bool,
    },
    /// Printed text (the packet), by the job or outside one.
    Print {
        error: bool,
    },
    Post(Post),
}

/// What a kit's process can do besides callbacks.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Abilities {
    /// It runs jobs.
    pub jobs: bool,
    /// The kit has a `start(kit)` function.
    pub start: bool,
    /// The kit has a `stop()` function.
    pub stop: bool,
}

/// A kit's own thread asks for a turn (`operandi.post`, a timer).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Post {
    pub label: String,
    /// A timer's id and which of its ticks this is.
    pub timer: Option<(u64, u64)>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// The next message and its packet; `None` when the other side closed.
pub(crate) fn read<T: DeserializeOwned>(
    reader: &mut impl Read,
) -> io::Result<Option<(T, Vec<u8>)>> {
    let mut header = [0; size_of::<u32>()];
    if reader.read(&mut header[..1])? == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[1..])?;
    let length = u32::from_le_bytes(header) as usize;
    if !(1..=MAX_FRAME_BYTES).contains(&length) {
        return Err(invalid("Invalid kit frame size"));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    let message = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    Ok(Some((message, read_packet(reader)?)))
}

fn read_packet(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut size = [0; size_of::<u64>()];
    reader.read_exact(&mut size)?;
    let size = u64::from_le_bytes(size);
    let mut bytes = Vec::new();
    while (bytes.len() as u64) < size {
        let want = CHUNK_BYTES.min(size - bytes.len() as u64);
        if reader.by_ref().take(want).read_to_end(&mut bytes)? as u64 != want {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    Ok(bytes)
}

pub(crate) fn write<T: Serialize>(
    writer: &mut impl Write,
    message: &T,
    packet: &[u8],
) -> io::Result<()> {
    let mut bytes = BoundedFrame(Vec::new());
    serde_json::to_writer(&mut bytes, message)?;
    writer.write_all(&(bytes.0.len() as u32).to_le_bytes())?;
    writer.write_all(&bytes.0)?;
    writer.write_all(&(packet.len() as u64).to_le_bytes())?;
    writer.write_all(packet)?;
    writer.flush()
}

struct BoundedFrame(Vec<u8>);

impl Write for BoundedFrame {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_FRAME_BYTES - self.0.len() {
            return Err(invalid("Kit frame is too large"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Most bytes in one callback's packet, each way. A job's calls and whole
/// meshes have no limit.
pub(crate) const MAX_BULK_BYTES: usize = 64 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_larger_than_a_callback_may_send_arrives_whole() {
        let packet = vec![7; MAX_BULK_BYTES + 3];
        let mut pipe = Vec::new();
        write(&mut pipe, &ToKit::Answer, &packet).unwrap();
        let (message, read) = read::<ToKit>(&mut pipe.as_slice()).unwrap().unwrap();
        assert!(matches!(message, ToKit::Answer));
        assert!(read == packet);
    }

    #[test]
    fn a_packet_that_ends_early_is_an_error() {
        let mut pipe = Vec::new();
        write(&mut pipe, &ToKit::Job, b"").unwrap();
        let size = pipe.len() - size_of::<u64>();
        pipe.truncate(size);
        // Claims far more than there is.
        pipe.extend_from_slice(&u64::MAX.to_le_bytes());
        pipe.extend_from_slice(b"short");
        assert!(read::<ToKit>(&mut pipe.as_slice()).is_err());
    }
}
