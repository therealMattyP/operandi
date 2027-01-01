//! Evaluation calls share the supervised process and ordering of kit UI callbacks.
use crate::callbacks::{CALLBACK_DEADLINE, CallbackHost, CallbackPort};
use crate::tool_meshes::ToolMeshes;
use operandi_core::kit_falloffs::KitFalloffs;
use operandi_core::kit_tools::{self, KitTools};
use operandi_core::kits::{
    kit_contract::KitContract,
    kit_meshop_bulk::{MeshCall, Runners, WorkerMeshOps},
    kit_selection_op::KitSelectionOps,
};
use operandi_kit_api::{
    fixture::{EvaluationKind, Reply, Request, Target},
    identity::{Document, KitGeneration, RequestStamp, Revision, Snapshot, SnapshotBasis},
    interaction::{Input, Modifiers},
    value::Value,
};
use operandi_kit_worker::{Abilities, Jobs, Notice, Worker, pages::PageRead};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, TryLockError, Weak};
use std::time::Duration;

pub(crate) struct Running {
    // Unregister operations before the worker connection is released.
    mesh_ops: Option<WorkerMeshOps>,
    selection_ops: Option<KitSelectionOps>,
    tools: Option<KitTools>,
    falloffs: Option<KitFalloffs>,
    /// The meshes the worker keeps for its tools and falloffs.
    meshes: Arc<ToolMeshes>,
    worker: Arc<Mutex<Worker>>,
    pub(crate) callbacks: CallbackHost,
    pub(crate) generation: KitGeneration,
    active: Arc<AtomicBool>,
    jobs: Jobs,
    pub(crate) abilities: Abilities,
}

#[derive(Clone)]
pub struct EvaluationPort {
    worker: Weak<Mutex<Worker>>,
    callbacks: CallbackPort,
    generation: KitGeneration,
    active: Arc<AtomicBool>,
}

impl Running {
    /// `edits_channels`: the kit may change channels of the scene's items.
    pub(crate) fn new(
        worker: Worker,
        contract: &KitContract,
        edits_channels: bool,
    ) -> Result<Self, String> {
        let generation = worker.generation();
        let (jobs, abilities) = (worker.jobs(), worker.abilities());
        let worker = Arc::new(Mutex::new(worker));
        let callbacks = CallbackHost::default();
        let active = Arc::new(AtomicBool::new(true));
        let port = EvaluationPort {
            worker: Arc::downgrade(&worker),
            callbacks: callbacks.port(),
            generation,
            active: active.clone(),
        };
        let mut running = Self {
            mesh_ops: None,
            selection_ops: None,
            tools: None,
            falloffs: None,
            meshes: Arc::new(ToolMeshes::new(port)),
            jobs,
            abilities,
            worker,
            callbacks,
            generation,
            active,
        };
        if !contract.meshops.is_empty() {
            let (positions, mesh) = (running.port(), running.port());
            let runners = Runners {
                positions: Box::new(move |call| crate::mesh_positions::run(&positions, call)),
                mesh: Box::new(move |call| whole_mesh(&mesh, EvaluationKind::Mesh, call)),
            };
            running.mesh_ops = Some(WorkerMeshOps::register_all(contract, runners)?);
        }
        if !contract.selection_ops.is_empty() {
            let port = running.port();
            let run = move |call: MeshCall<'_>| whole_mesh(&port, EvaluationKind::Selection, call);
            running.selection_ops = Some(KitSelectionOps::register(
                &contract.kit,
                &contract.selection_ops,
                Box::new(run),
            ));
        }
        if !contract.tools.is_empty() {
            let runner = running.meshes.clone();
            let hears = running.meshes.clone();
            let runners = kit_tools::Runners {
                evaluate: Box::new(move |call| runner.run(call)),
                event: Box::new(move |call| hears.run_event(call)),
                edits_channels,
            };
            let tools = KitTools::register_all(&contract.kit, &contract.tools, runners, true);
            running.tools = Some(tools);
        }
        if !contract.falloffs.is_empty() {
            let weighs = running.meshes.clone();
            let runner = Box::new(move |call: &_| weighs.run_weights(call));
            running.falloffs = Some(KitFalloffs::register(
                &contract.kit,
                &contract.falloffs,
                runner,
            ));
        }
        Ok(running)
    }

    pub(crate) fn port(&self) -> EvaluationPort {
        EvaluationPort {
            worker: Arc::downgrade(&self.worker),
            callbacks: self.callbacks.port(),
            generation: self.generation,
            active: self.active.clone(),
        }
    }

    /// Lets the kit drop the meshes its tools and falloffs are done with.
    pub(crate) fn release_tool_meshes(&self) {
        self.meshes.release();
    }

    /// Whether Mesh Stacks may hold something of this kit's.
    pub(crate) fn has_mesh_ops(&self) -> bool {
        self.mesh_ops.is_some() || self.selection_ops.is_some() || self.falloffs.is_some()
    }

    pub(crate) fn jobs(&self) -> Jobs {
        self.jobs.clone()
    }

    /// The process alone, for a kit that is going (jobs.rs).
    pub(crate) fn worker(&self) -> Arc<Mutex<Worker>> {
        self.worker.clone()
    }

    /// Whether callbacks wait, and what the kit sent by itself.
    pub(crate) fn poll(&self) -> Result<(bool, Vec<Notice>), String> {
        match self.worker.try_lock() {
            Ok(mut worker) => {
                let waiting = self.callbacks.poll(&mut worker)?;
                Ok((waiting, worker.take_notices()))
            }
            Err(TryLockError::WouldBlock) => Ok((true, Vec::new())),
            Err(TryLockError::Poisoned(_)) => Err("Kit worker is unavailable".into()),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.active.store(false, Ordering::Release);
    }
}

impl EvaluationPort {
    pub fn is_live(&self) -> bool {
        self.active.load(Ordering::Acquire) && self.worker.strong_count() != 0
    }

    pub fn generation(&self) -> KitGeneration {
        self.generation
    }

    pub fn run(
        &self,
        kind: EvaluationKind,
        callback: &str,
        basis: Option<SnapshotBasis>,
        arguments: serde_json::Value,
        bytes: Vec<u8>,
    ) -> Result<(Vec<Value>, Option<PageRead>), String> {
        let (reply, bytes) = self.run_reply(kind, callback, basis, arguments, bytes)?;
        let Reply::Evaluated { values, .. } = reply else {
            return Err("Unexpected kit evaluation reply".into());
        };
        Ok((values, bytes))
    }

    /// `run` for any evaluation kind: the whole reply. Waits for it, so
    /// never call it while painting (item drawings use `submit`).
    pub fn run_reply(
        &self,
        kind: EvaluationKind,
        callback: &str,
        basis: Option<SnapshotBasis>,
        arguments: serde_json::Value,
        bytes: Vec<u8>,
    ) -> Result<(Reply, Option<PageRead>), String> {
        let stamp = self.submit(kind, callback, basis, arguments, bytes)?;
        self.wait(stamp)
    }

    /// Runs a tool's function, which works on a whole mesh. `size` is that of
    /// the mesh, which `bytes` may leave out.
    pub(crate) fn run_mesh(
        &self,
        kind: EvaluationKind,
        callback: &str,
        arguments: serde_json::Value,
        bytes: Vec<u8>,
        size: usize,
    ) -> Result<PageRead, String> {
        let request = self.request(kind, callback, None, arguments)?;
        let stamp = request.stamp;
        self.callbacks
            .send_bulk(request, bytes, patience(kind, size))?;
        let (_, bytes) = self.wait(stamp)?;
        bytes.ok_or_else(|| "The kit's function returned nothing".into())
    }

    /// Tells the kit something about its meshes without waiting for it.
    pub(crate) fn tell(&self, kind: EvaluationKind, callback: &str, arguments: serde_json::Value) {
        if let Ok(request) = self.request(kind, callback, None, arguments) {
            self.callbacks.notify(request);
        }
    }

    fn wait(&self, stamp: RequestStamp) -> Result<(Reply, Option<PageRead>), String> {
        let worker = self.worker.upgrade().ok_or("Kit worker is off")?;
        let host = self.callbacks.host()?;
        let result = wait_for_reply(&worker, &host, &self.callbacks, stamp);
        if result.is_err() {
            self.callbacks.cancel_stamp(stamp);
        }
        if !self.active.load(Ordering::Acquire) {
            return Err("Kit worker stopped during evaluation".into());
        }
        result
    }

    /// Queue an evaluation without waiting. The app's worker poll sends it;
    /// [`Self::reply`] collects the answer on a later frame.
    pub fn submit(
        &self,
        kind: EvaluationKind,
        callback: &str,
        basis: Option<SnapshotBasis>,
        arguments: serde_json::Value,
        bytes: Vec<u8>,
    ) -> Result<RequestStamp, String> {
        let request = self.request(kind, callback, basis, arguments)?;
        let stamp = request.stamp;
        let patience = patience(kind, bytes.len());
        self.callbacks.send_bulk(request, bytes, patience)?;
        Ok(stamp)
    }

    fn request(
        &self,
        kind: EvaluationKind,
        callback: &str,
        basis: Option<SnapshotBasis>,
        arguments: serde_json::Value,
    ) -> Result<Request, String> {
        if !self.active.load(Ordering::Acquire) || self.worker.strong_count() == 0 {
            return Err("Kit worker is off".into());
        }
        let sequence = self.callbacks.sequence()?;
        let basis = basis.unwrap_or(SnapshotBasis {
            document: Document(0),
            snapshot: Snapshot(sequence.0),
            revision: Revision(0),
        });
        let stamp = RequestStamp {
            generation: self.generation(),
            document: basis.document,
            sequence,
        };
        Ok(Request {
            stamp,
            basis,
            target: Target::Evaluate {
                callback: callback.to_owned(),
                kind,
            },
            input: Input::Evaluate { arguments },
            modifiers: Modifiers::default(),
        })
    }

    /// The answer to a submitted evaluation, once it has come.
    pub fn reply(&self, stamp: RequestStamp) -> Result<Option<Reply>, String> {
        Ok(self
            .callbacks
            .reply_packet(stamp)?
            .map(|(response, _)| response.body))
    }

    /// The answer to a submitted evaluation with its bulk data (an item
    /// drawing's surface numbers), once it has come.
    pub fn reply_bulk(&self, stamp: RequestStamp) -> Result<Option<(Reply, Vec<u8>)>, String> {
        Ok(self.callbacks.reply_packet(stamp)?.map(|(response, page)| {
            let bytes = page.map_or_else(Vec::new, |page| page.as_ref().to_vec());
            (response.body, bytes)
        }))
    }

    /// Drop a submitted evaluation whose answer is no longer wanted.
    pub fn cancel(&self, stamp: RequestStamp) {
        self.callbacks.cancel_stamp(stamp);
    }
}

/// How long an evaluation may take. A whole mesh gets what a Python Mesh Op
/// gets, and more for a big one: a step that is slow for its size is stopped,
/// a big scene isn't.
fn patience(kind: EvaluationKind, bytes: usize) -> Duration {
    const MESH: Duration = Duration::from_secs(10);
    const BYTES_PER_SECOND: usize = 4 * 1024 * 1024;
    if matches!(
        kind,
        EvaluationKind::Mesh
            | EvaluationKind::ToolEvent
            | EvaluationKind::Falloff
            | EvaluationKind::Selection
    ) {
        MESH + Duration::from_secs((bytes / BYTES_PER_SECOND) as u64)
    } else {
        CALLBACK_DEADLINE
    }
}

/// Runs a step that returns a whole mesh, or a selection of one.
fn whole_mesh(
    port: &EvaluationPort,
    kind: EvaluationKind,
    call: MeshCall<'_>,
) -> Result<Box<dyn AsRef<[u8]>>, String> {
    let arguments = serde_json::json!({ "values": call.values, "seconds": call.time });
    let (values, bytes) = port.run(kind, call.callback, None, arguments, call.packet)?;
    if !values.is_empty() {
        return Err("A Mesh Stack callback returned channel values".into());
    }
    let bytes = bytes.ok_or("The Mesh Stack callback returned no mesh")?;
    Ok(Box::new(bytes))
}

fn wait_for_reply(
    worker: &Mutex<Worker>,
    host: &CallbackHost,
    port: &CallbackPort,
    stamp: RequestStamp,
) -> Result<(Reply, Option<PageRead>), String> {
    // The worker reader owns waiting on the pipe. Poll only while this
    // synchronous evaluation needs its batch and yield between polls.
    const POLL: Duration = Duration::from_millis(1);
    loop {
        if let Some((reply, bytes)) = port.reply_packet(stamp)? {
            return Ok((reply.body, bytes));
        }
        if port.expired(stamp)? {
            return Err("Kit evaluation timed out".into());
        }
        {
            let mut worker = worker.lock().map_err(|_| "Kit worker is unavailable")?;
            host.poll(&mut worker)?;
        }
        std::thread::sleep(POLL);
    }
}
