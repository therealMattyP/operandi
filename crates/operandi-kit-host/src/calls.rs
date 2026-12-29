//! Running a kit's `[[command]] callback` functions.
use crate::workers::{Activation, Workers};
use crate::{Result, Shown, source};
use operandi_core::Editor;
use operandi_core::kits::kit_commands::{self, Effect, KitCommand};
use operandi_kit_worker::Jobs;
use operandi_python::Script;
use operandi_python::kit_jobs::{self, KitJob};
use std::collections::BTreeMap;

/// The function of a kit command as a job. A query's answer comes back.
pub fn callback_job(kit: &KitCommand, given: &[Option<String>]) -> Result<KitJob> {
    let function = kit.decl.callback.as_deref().unwrap_or_default();
    let make = match kit.decl.effect() {
        Effect::Query => kit_jobs::query_job,
        Effect::Edit | Effect::Ui | Effect::SideEffect => kit_jobs::command_job,
    };
    let args = kit.values(given)?;
    Ok(make(&kit.kit_id, function, kit.decl.label(), &args))
}

/// The kits as they run now, for a caller that waits for a command to end and
/// wants what its function returned. Cheap to make and to clone.
#[derive(Clone, Default)]
pub struct KitCalls(BTreeMap<String, Called>);

/// One kit: its program, or why it can't run now, and its grey commands.
#[derive(Clone)]
struct Called {
    jobs: Result<Jobs>,
    shown: Shown,
}

impl Workers {
    pub fn calls(&self) -> KitCalls {
        let called = |(id, kit): (&String, &Activation)| {
            let jobs = self.jobs(id);
            let shown = kit.shown.clone();
            (id.clone(), Called { jobs, shown })
        };
        KitCalls(self.kits.iter().map(called).collect())
    }
}

impl KitCalls {
    /// `line` started, when a kit's function runs it; `None` for every other
    /// line.
    pub fn line(&self, e: &Editor, line: &str) -> Option<Result<Script>> {
        let first = line.split_whitespace().next()?;
        let kit = kit_commands::find(e, first)?;
        let given = operandi_core::command_line::tokens(line)
            .map_err(String::from)
            .and_then(|words| kit.bind_words(&words[1..]));
        match given {
            Ok(given) => self.command(e, &kit, &given),
            Err(error) => kit.decl.callback.as_ref().map(|_| Err(error)),
        }
    }

    /// The same for a command whose arguments are read already.
    pub fn command(
        &self,
        e: &Editor,
        kit: &KitCommand,
        given: &[Option<String>],
    ) -> Option<Result<Script>> {
        if kit.decl.callback.is_some() {
            return Some(self.start(e, kit, given));
        }
        // A command whose one line is another's (loops are refused when the
        // kit loads).
        match kit.decl.run.as_slice() {
            [_] if !kit.asks(given)
                && let Err(why) = self.allow(e, kit) =>
            {
                Some(Err(why))
            }
            [_] => self.line(e, kit.lines(given).ok()?.first()?),
            _ => None,
        }
    }

    /// A grey command doesn't run, whoever asks.
    fn allow(&self, e: &Editor, kit: &KitCommand) -> Result<()> {
        match self.0.get(&kit.kit_id) {
            Some(called) => called.shown.allow(kit, &e.scene),
            None => Shown::default().allow(kit, &e.scene),
        }
    }

    fn start(&self, e: &Editor, kit: &KitCommand, given: &[Option<String>]) -> Result<Script> {
        let mut job = callback_job(kit, given)?;
        job.code = kit_jobs::answering(&job.code);
        let off = || Err(format!("Kit {} is off", kit.kit_id));
        let called = self.0.get(&kit.kit_id);
        let jobs = called.map_or_else(off, |called| called.jobs.clone())?;
        self.allow(e, kit)?;
        Script::start_in(&jobs, source(&job)).map_err(|e| format!("{}: {e}", kit.decl.name))
    }
}
