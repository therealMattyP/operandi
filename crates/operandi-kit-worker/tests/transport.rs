use operandi_kit_api::fixture::{EvaluationKind, Exchange, Recording, Reply, Request, Target};
use operandi_kit_api::identity::{Document, Sequence, SnapshotBasis};
use operandi_kit_worker::{Event, Worker, WorkerError};
use std::process::Command;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);
const STALL: Duration = Duration::from_millis(100);
/// Starting a worker: the first launch of a freshly built binary can take
/// several seconds on macOS (the system scans it) or on a loaded machine.
/// The 5 s limit timed out in merge checks; a request's limit stays WAIT.
const START_WAIT: Duration = Duration::from_secs(60);

fn exchange() -> Exchange {
    let mut recording: Recording =
        serde_json::from_str(include_str!("../../../fixtures/kit-api/v1/exchanges.json")).unwrap();
    recording.exchanges.remove(0)
}

fn wait(worker: &mut Worker, basis: Option<SnapshotBasis>) -> Result<Event, WorkerError> {
    wait_up_to(worker, basis, WAIT)
}

fn wait_up_to(
    worker: &mut Worker,
    basis: Option<SnapshotBasis>,
    limit: Duration,
) -> Result<Event, WorkerError> {
    let end = Instant::now() + limit;
    loop {
        if let Some(event) = worker.poll(basis)? {
            return Ok(event);
        }
        assert!(Instant::now() < end, "test worker delivered no event");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn start(mode: &str) -> Worker {
    let mut worker = Worker::spawn(
        Command::new(env!("CARGO_BIN_EXE_operandi-kit-worker")).arg(mode),
        START_WAIT,
    )
    .unwrap();
    assert!(matches!(
        wait_up_to(&mut worker, None, START_WAIT).unwrap(),
        Event::Ready
    ));
    worker
}

fn request(worker: &Worker, sequence: u64) -> Request {
    let mut request = exchange().request;
    request.stamp.generation = worker.generation();
    request.stamp.sequence = Sequence(sequence);
    request
}

fn expect_echo(worker: &mut Worker, sequence: u64) {
    let request = request(worker, sequence);
    worker.submit(request.clone(), WAIT).unwrap();
    let Event::Reply(reply) = wait(worker, Some(request.basis)).unwrap() else {
        panic!("expected the recorded echo reply");
    };
    let mut recorded = exchange().reply;
    recorded.stamp = request.stamp;
    recorded.body = Reply::Echo { value: request };
    assert_eq!(*reply, recorded);
}

#[test]
fn kit_worker_timeout_and_recovery_leave_the_other_worker_running() {
    let mut blocked = start("stall");
    let mut other = start("echo");
    let previous_generation = blocked.generation();
    let other_generation = other.generation();
    let pending = request(&blocked, 1);
    blocked.submit(pending.clone(), STALL).unwrap();
    assert!(matches!(
        blocked.submit(pending.clone(), WAIT),
        Err(WorkerError::Busy)
    ));
    expect_echo(&mut other, 1);
    assert!(matches!(
        wait(&mut blocked, Some(pending.basis)),
        Err(WorkerError::Timeout)
    ));
    assert!(matches!(
        blocked.submit(pending.clone(), WAIT),
        Err(WorkerError::Disconnected)
    ));

    let mut recovered = start("echo");
    assert_ne!(recovered.generation(), previous_generation);
    assert!(matches!(
        recovered.submit(pending, WAIT),
        Err(WorkerError::Stale)
    ));
    expect_echo(&mut recovered, 1);
    assert_eq!(other.generation(), other_generation);
    expect_echo(&mut other, 2);
}

#[test]
fn kit_worker_rejects_wrong_reply_and_handles_child_exit() {
    for mode in ["wrong", "crash"] {
        let mut worker = start(mode);
        let request = request(&worker, 1);
        worker.submit(request.clone(), WAIT).unwrap();
        let failure = wait(&mut worker, Some(request.basis)).unwrap_err();
        match mode {
            "wrong" => assert!(matches!(failure, WorkerError::Protocol(_))),
            _ => assert!(matches!(failure, WorkerError::Disconnected)),
        }
    }
}

#[test]
fn kit_worker_rejects_reused_sequence_and_discards_a_superseded_document() {
    let mut worker = start("echo");
    expect_echo(&mut worker, 2);
    assert!(matches!(
        worker.submit(request(&worker, 2), WAIT),
        Err(WorkerError::Stale)
    ));
    let request = request(&worker, 3);
    worker.submit(request.clone(), WAIT).unwrap();
    let other_document = SnapshotBasis {
        document: Document(123),
        ..request.basis
    };
    let deadline = Instant::now() + WAIT;
    loop {
        assert!(worker.poll(Some(other_document)).unwrap().is_none());
        match worker.submit(self::request(&worker, 4), WAIT) {
            Ok(()) => break,
            Err(WorkerError::Busy) => assert!(Instant::now() < deadline),
            Err(error) => panic!("{error}"),
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn kit_worker_page_ranges_expire_and_retained_copies_count_towards_quota() {
    use operandi_kit_api::identity::KitGeneration;
    use operandi_kit_worker::pages::{PageRange, Pages};

    let mut pages = Pages::new(KitGeneration(1), 4);
    let mut input = *b"loon";
    let page = pages.publish(&input).unwrap();
    input[3] = b'm';
    let range = PageRange {
        offset: 1,
        length: 2,
        ..page
    };
    let retained = pages.read(range).unwrap();
    assert!(
        pages
            .read(PageRange {
                offset: 2,
                length: u64::MAX,
                ..page
            })
            .is_none()
    );
    assert!(
        pages
            .read(PageRange {
                generation: KitGeneration(2),
                ..page
            })
            .is_none()
    );
    pages.release(page);
    assert!(pages.read(range).is_none());
    assert!(pages.publish(&input).is_none());
    assert_eq!(retained.as_ref(), b"oo");
    drop(retained);
    let page = pages.publish(&input).unwrap();
    let retained = pages.read(page).unwrap();
    pages.revoke();
    assert!(pages.read(page).is_none());
    assert!(pages.publish(&input).is_none());
    assert_eq!(retained.as_ref(), b"loom");
}

#[test]
fn kit_worker_transfers_bulk_bytes_and_revokes_the_lease_after_stop() {
    let mut worker = start("echo");
    let page = worker.pages().publish(b"some packed data").unwrap();
    let range = operandi_kit_worker::pages::PageRange {
        offset: 5,
        length: 6,
        ..page
    };
    let request = request(&worker, 1);
    worker
        .submit_bulk(request.clone(), Some(range), WAIT)
        .unwrap();
    worker.pages().release(page);
    worker.poll_idle().unwrap();
    let Event::BulkReply(reply, result) = wait(&mut worker, Some(request.basis)).unwrap() else {
        panic!("expected a bulk reply");
    };
    assert_eq!(reply.stamp, request.stamp);
    let retained = worker.pages().read(result).unwrap();
    worker.stop();
    assert!(worker.pages().read(result).is_none());
    assert_eq!(retained.as_ref(), b"packed");
}

/// A whole mesh is as big as it is; nothing else gets past the limit, and the
/// mesh leaves the others their room.
#[test]
fn kit_worker_carries_a_mesh_bigger_than_a_callbacks_packet() {
    use operandi_kit_worker::{MAX_PACKET_BYTES, publish};

    let mut worker = start("mesh");
    let mut request = request(&worker, 1);
    let target = |kind| Target::Evaluate {
        kind,
        callback: "build".into(),
    };
    request.input = operandi_kit_api::interaction::Input::Evaluate {
        arguments: serde_json::json!({}),
    };
    let packet: std::sync::Arc<[u8]> = vec![7; MAX_PACKET_BYTES + 1].into();
    request.target = target(EvaluationKind::MeshPositions);
    let page = publish(worker.pages(), &request.target, packet.clone()).unwrap();
    assert!(matches!(
        worker.submit_bulk(request.clone(), Some(page), WAIT),
        Err(WorkerError::BulkQuota)
    ));
    worker.pages().release(page);
    request.target = target(EvaluationKind::Mesh);
    let page = publish(worker.pages(), &request.target, packet.clone()).unwrap();
    // All the room there is, counting the packet refused above.
    assert!(worker.pages().publish(&packet[2..]).is_some());
    worker
        .submit_bulk(request.clone(), Some(page), START_WAIT)
        .unwrap();
    worker.pages().release(page);
    let reply = wait_up_to(&mut worker, Some(request.basis), START_WAIT).unwrap();
    let Event::BulkReply(_, page) = reply else {
        panic!("expected the mesh back");
    };
    assert!(worker.pages().read(page).unwrap().as_ref() == &packet[..]);
}
