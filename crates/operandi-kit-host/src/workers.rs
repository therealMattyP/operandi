//! One supervised process per kit that is on.
use crate::catalog::{catalog, check_interaction, has};
use crate::evaluation::{self, EvaluationPort};
use crate::{CallbackPort, Result, Shown, driver_host, jobs};
use operandi_core::eval_state::RuntimeHost;
use operandi_core::kits::kit_contract::KitContract;
use operandi_core::kits::kit_driver_package::DriverContribution;
use operandi_core::kits::kit_items::{KitItemKind, set_worker_item_kinds};
use operandi_core::kits::kit_tool_decl::ToolDecl;
use operandi_core::kits::kit_worker_package::{
    EntryPoint, Interaction, WorkerPackage, WorkerStage,
};
use operandi_kit_worker::api::fixture::{Request, Target};
use operandi_kit_worker::api::identity::{
    Document, KitGeneration, Revision, Sequence, Snapshot, SnapshotBasis,
};
use operandi_kit_worker::api::interaction::{Input, Modifiers};
use operandi_kit_worker::{Event, WORKER_ARG, Worker};
use operandi_python::kit_jobs;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;

/// Startup includes the runtime and the kit's top-level imports.
const STARTUP: Duration = Duration::from_secs(5);
/// The enable probe uses the brief's final interactive reply deadline.
const PROBE: Duration = Duration::from_millis(250);
/// Poll while there is a startup or probe to display in Kit Manager.
const POLL: Duration = Duration::from_millis(16);
const IDLE_POLL: Duration = Duration::from_millis(100);

/// What one [`Workers::poll`] did.
pub struct Polled {
    /// Poll again after this long; `None` while no kit needs it.
    pub again: Option<Duration>,
    /// Kits passed or failed the check of their files, so what kits add
    /// has to be read again.
    pub kits_changed: bool,
    /// Kits' Mesh Stack callbacks came or went: computed results are old.
    pub mesh_ops_changed: bool,
}

/// A kit whose program runs.
pub struct RunningKit<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub generation: KitGeneration,
    pub interaction: &'a Interaction,
    pub writes_channels: bool,
    /// Its `[[tool]]`s.
    pub tools: &'a [ToolDecl],
    pub callbacks: CallbackPort,
    pub evaluation: EvaluationPort,
}

/// The kits that run in their own processes. The app and the headless bridge
/// each keep one, and poll it.
#[derive(Default)]
pub struct Workers {
    pub(crate) kits: BTreeMap<String, Activation>,
    mesh_generations: BTreeSet<KitGeneration>,
    /// Kits turned off whose `stop()` hasn't run yet.
    pub(crate) leaving: Vec<jobs::Leaving>,
    program: Option<PathBuf>,
}

pub(crate) struct Activation {
    pub(crate) name: String,
    pub(crate) digest: String,
    pub(crate) interaction: Interaction,
    pub(crate) writes_channels: bool,
    pub(crate) contract: Option<KitContract>,
    pub(crate) drivers: Vec<DriverContribution>,
    /// The installed files are checked against the approval, so the parts of the kit
    /// that need no worker (menus, panels, importers...) are on. They stay
    /// on when its worker fails.
    pub(crate) checked: bool,
    pub(crate) state: State,
    /// How it shows its commands' buttons.
    pub(crate) shown: Shown,
}

pub(crate) enum State {
    /// Reading the installed files to compare them with the approval.
    Checking(Receiver<Result<WorkerPackage>>),
    /// The kit has no program of its own to run.
    NoWorker,
    Loading(Receiver<Result<WorkerStage>>),
    Starting(Worker),
    Probing(Worker),
    Running(evaluation::Running),
    Failed(String),
}

impl Activation {
    /// A kit with no worker yet, or none any more.
    pub(crate) fn idle(state: State) -> Self {
        Self {
            name: String::new(),
            digest: String::new(),
            interaction: Interaction::default(),
            writes_channels: false,
            contract: None,
            drivers: Vec::new(),
            checked: false,
            state,
            shown: Shown::default(),
        }
    }
}

impl Workers {
    /// Stop kit `id`'s worker and take its item kinds out.
    pub fn stop(&mut self, id: &str) {
        self.retire(id);
        set_worker_item_kinds(id, Vec::new());
    }

    /// Whether a kit's files are still being compared with its approval.
    pub fn checking(&self) -> bool {
        self.kits
            .values()
            .any(|kit| matches!(kit.state, State::Checking(_)))
    }

    /// The kits whose installed files may run (`KitState::checked`).
    pub fn checked(&self) -> BTreeSet<String> {
        self.kits
            .iter()
            .filter(|(_, kit)| kit.checked)
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn tool_label(&self, id: &str) -> Option<&str> {
        let activation = self.kits.get(id)?;
        matches!(activation.state, State::Running(..)).then_some(())?;
        activation.interaction.tool.as_deref()
    }

    pub fn shown(&self, id: &str) -> Option<&Shown> {
        self.kits.get(id).map(|kit| &kit.shown)
    }

    pub fn shown_mut(&mut self, id: &str) -> Option<&mut Shown> {
        self.kits.get_mut(id).map(|kit| &mut kit.shown)
    }

    pub fn evaluation(&self, id: &str) -> Option<EvaluationPort> {
        match &self.kits.get(id)?.state {
            State::Running(running) => Some(running.port()),
            _ => None,
        }
    }

    /// The kits whose programs run now.
    pub fn running(&self) -> impl Iterator<Item = RunningKit<'_>> {
        self.kits.iter().filter_map(|(id, kit)| match &kit.state {
            State::Running(running) => Some(RunningKit {
                id,
                name: &kit.name,
                generation: running.generation,
                interaction: &kit.interaction,
                writes_channels: kit.writes_channels,
                tools: kit.contract.as_ref().map_or(&[], |c| &c.tools),
                callbacks: running.callbacks.port(),
                evaluation: running.port(),
            }),
            _ => None,
        })
    }

    /// The running drivers, for the evaluator of the document `basis` is of.
    pub fn driver_host(&self, basis: SnapshotBasis) -> Option<Arc<dyn RuntimeHost>> {
        driver_host::DriverHost::active(self, basis)
    }

    /// The program kits run in, when it isn't this one (tests). It calls
    /// [`crate::run_child_if_requested`] as it starts.
    pub fn set_program(&mut self, program: PathBuf) {
        self.program = Some(program);
    }

    /// Whether no kit is on its way to running any more.
    pub fn settled(&self) -> bool {
        self.kits.values().all(|kit| {
            matches!(
                kit.state,
                State::Running(_) | State::NoWorker | State::Failed(_)
            )
        })
    }

    /// The kits that can't run, and why.
    pub fn failures(&self) -> impl Iterator<Item = (&str, &str)> {
        self.kits.iter().filter_map(|(id, kit)| match &kit.state {
            State::Failed(reason) => Some((id.as_str(), reason.as_str())),
            _ => None,
        })
    }

    /// Turn every kit off; each may still run its `stop()`.
    pub fn stop_all(&mut self) {
        for id in self.kits.keys().cloned().collect::<Vec<_>>() {
            self.stop(&id);
        }
    }

    pub fn is_known(&self, id: &str) -> bool {
        self.kits.contains_key(id)
    }

    pub fn status(&mut self, id: &str) -> (bool, &str) {
        if self.evaluation(id).is_some() {
            return (true, "Worker on");
        }
        match self.kits.get(id).map(|kit| &kit.state) {
            Some(State::NoWorker) => (true, "On"),
            Some(State::Checking(_)) => (true, "Checking its files…"),
            Some(State::Starting(_) | State::Loading(_) | State::Probing(_)) => {
                (true, "Starting worker…")
            }
            Some(State::Failed(reason)) => (false, reason),
            _ => (false, "Worker off"),
        }
    }

    pub fn activate(&mut self, package: WorkerPackage) -> Result<String> {
        let id = package.manifest.kit.id.clone();
        let catalog = catalog(&package)?;
        let interaction = package.interaction.clone();
        check_interaction(&interaction, &catalog)?;
        let writes_channels = has(&catalog, "scene.channels.edit");
        if self.kits.get(&id).is_some_and(|kit| {
            kit.digest == package.digest && !matches!(kit.state, State::Failed(_))
        }) {
            return Ok(format!("Kit {id} worker is already enabled"));
        }
        self.retire(&id);
        let digest = package.digest.clone();
        let contract = package.contract().clone();
        let drivers = package.drivers().to_vec();
        // Item kinds join the table now, so items keep their Properties
        // while the worker starts; they draw as boxes until it answers.
        let name = package.manifest.kit.name.clone();
        set_worker_item_kinds(
            &id,
            package
                .items()
                .iter()
                .map(|decl| KitItemKind::new(&id, &name, decl))
                .collect(),
        );
        let (state, message) = if package.entry == EntryPoint::None {
            (State::NoWorker, format!("Kit {id} is on"))
        } else {
            let (send, receive) = sync_channel(1);
            std::thread::Builder::new()
                .name(format!("Kit {id} startup"))
                .spawn(move || {
                    let _ = send.send(package.stage());
                })
                .map_err(|e| e.to_string())?;
            let message = format!("Starting Kit {id} worker");
            (State::Loading(receive), message)
        };
        self.kits.insert(
            id.clone(),
            Activation {
                name,
                digest,
                interaction,
                writes_channels,
                contract: Some(contract),
                drivers,
                checked: true,
                state,
                shown: Shown::default(),
            },
        );
        Ok(message)
    }

    fn mesh_ops_changed(&mut self) -> bool {
        let running: BTreeSet<_> = self
            .kits
            .values()
            .filter_map(|kit| {
                if let State::Running(running) = &kit.state
                    && running.has_mesh_ops()
                {
                    return Some(running.generation);
                }
                None
            })
            .collect();
        let changed = running != self.mesh_generations;
        self.mesh_generations = running;
        changed
    }

    /// One turn of every kit: starts the ones whose files are checked, sends
    /// callbacks and takes answers.
    pub fn poll(&mut self) -> Polled {
        self.poll_leaving();
        let mut checked = Vec::new();
        let mut again: Option<Duration> = None;
        for (id, kit) in &mut self.kits {
            let mut active = false;
            let next = match &mut kit.state {
                State::Checking(receiver) => {
                    match receiver.try_recv() {
                        Ok(package) => checked.push((id.clone(), package)),
                        Err(TryRecvError::Empty) => {}
                        Err(TryRecvError::Disconnected) => {
                            checked.push((id.clone(), Err("The file check stopped".into())));
                        }
                    }
                    None
                }
                State::Loading(receiver) => match receiver.try_recv() {
                    Ok(Ok(stage)) => Some(match start(stage, self.program.as_deref()) {
                        Ok(worker) => State::Starting(worker),
                        Err(error) => State::Failed(error),
                    }),
                    Ok(Err(error)) => Some(State::Failed(error)),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => {
                        Some(State::Failed("Worker startup stopped".into()))
                    }
                },
                State::Starting(worker) => match worker.poll(None) {
                    Ok(Some(Event::Ready)) => {
                        let probe = probe(worker);
                        match worker.submit(probe, PROBE) {
                            Ok(()) => transition(&mut kit.state, State::Probing),
                            Err(error) => Some(State::Failed(error.to_string())),
                        }
                    }
                    Ok(_) => None,
                    Err(error) => Some(State::Failed(error.to_string())),
                },
                State::Probing(worker) => match worker.poll(Some(probe_basis())) {
                    Ok(Some(Event::Reply(_))) => {
                        let contract = kit.contract.as_ref().expect("probed worker has a contract");
                        let edits_channels = kit.writes_channels;
                        transition(&mut kit.state, |worker| {
                            match evaluation::Running::new(worker, contract, edits_channels) {
                                Ok(running) => {
                                    if running.abilities.start {
                                        kit_jobs::push(kit_jobs::start_own_job(id, &kit.name));
                                    }
                                    State::Running(running)
                                }
                                Err(error) => State::Failed(error),
                            }
                        })
                    }
                    Ok(Some(_)) => Some(State::Failed("Unexpected worker probe reply".into())),
                    Ok(None) => None,
                    Err(error) => Some(State::Failed(error.to_string())),
                },
                State::Running(running) => match running.poll() {
                    Ok((pending, notices)) => {
                        active = pending;
                        running.release_tool_meshes();
                        jobs::receive(id, notices);
                        None
                    }
                    Err(error) => Some(State::Failed(error)),
                },
                State::Failed(_) | State::NoWorker => None,
            };
            if let Some(next) = next {
                kit.state = next;
            }
            let wait = match kit.state {
                State::Failed(_) | State::NoWorker => continue,
                State::Running(..) if !active => IDLE_POLL,
                _ => POLL,
            };
            again = Some(again.map_or(wait, |least| least.min(wait)));
        }
        let kits_changed = !checked.is_empty();
        for (id, package) in checked {
            self.start_or_say_why(&id, package);
        }
        Polled {
            again,
            kits_changed,
            mesh_ops_changed: self.mesh_ops_changed(),
        }
    }
}

fn transition(state: &mut State, next: impl FnOnce(Worker) -> State) -> Option<State> {
    match std::mem::replace(state, State::Failed(String::new())) {
        State::Starting(worker) | State::Probing(worker) => Some(next(worker)),
        other => Some(other),
    }
}

fn start(stage: WorkerStage, program: Option<&Path>) -> Result<Worker> {
    // The program itself is every kit's (`run_child_if_requested`).
    let exe = match program {
        Some(program) => program.to_owned(),
        None => std::env::current_exe().map_err(|e| e.to_string())?,
    };
    let mut command = Command::new(exe);
    command.arg(WORKER_ARG).arg(stage.directory());
    let mut worker =
        Worker::spawn_waking(&mut command, STARTUP, kit_jobs::wake).map_err(|e| e.to_string())?;
    worker.keep_alive(stage);
    Ok(worker)
}

fn probe_basis() -> SnapshotBasis {
    SnapshotBasis {
        document: Document(0),
        snapshot: Snapshot(0),
        revision: Revision(0),
    }
}

fn probe(worker: &Worker) -> Request {
    Request {
        stamp: operandi_kit_worker::api::identity::RequestStamp {
            generation: worker.generation(),
            document: Document(0),
            sequence: Sequence(0),
        },
        basis: probe_basis(),
        target: Target::Echo,
        modifiers: Modifiers::default(),
        input: Input::Text {
            text: "Operandi".into(),
        },
    }
}
