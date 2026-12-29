//! Starts and stops projects, and hands out leases.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, Sender, SyncSender, TrySendError, channel, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use tokio::sync::watch;
use zonk_board::{Board, Sockets};
use zonk_engine::{Catalog, Problem, Program, Run};
use zonk_errors::ZonkError;
use zonk_modules::Modules;
use zonk_store::{Entry, EntryKind, Stamp};
use zonk_util::sync::{Changes, lock};
use zonk_wire::{Lease, Live, RunId, Running};

use crate::{
    connect::Connected,
    error::{Broke, RunError},
    event::{Ask, Caller, Event, StartedBy, StoppedBy},
    thread::{Audience, Job},
};

const MOST_RUNNING: usize = 8;
/// Outputs confirm within half a second each. After this the thread itself must be stuck.
const STOP_LIMIT: Duration = Duration::from_secs(5);
/// A project shows what it does 10 times a second. After this long without it, it is stuck.
const SILENT_LIMIT: Duration = Duration::from_secs(10);
/// How many events may wait for one listener. A listener this far behind misses what comes
/// next, so that it can't hold up a running project or fill the Pi's memory.
pub const LISTENER_LIMIT: usize = 10_000;

/// Runs projects on one board.
pub struct Runner {
    board: Result<Arc<dyn Board>, ZonkError>,
    modules: Modules,
    catalog: Catalog,
    shared: Arc<Shared>,
    /// Held while starting, so two starts can't both find the same socket free.
    starting: Mutex<()>,
    /// The threads of runs that may not have ended, so shutting down can wait for them.
    threads: Mutex<Vec<JoinHandle<()>>>,
}

/// A project to run.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    /// The project's ID.
    pub project: &'a str,
    /// Its name, for messages about its leases.
    pub name: &'a str,
    /// What Blockly saved.
    pub workspace: &'a str,
    /// What started it.
    pub by: StartedBy,
    /// Who asked for it.
    pub caller: &'a Caller,
    /// Decides its random numbers.
    pub seed: u64,
    /// The blocks to pause before. A project that starts with the Pi has none.
    pub breakpoints: &'a BTreeSet<String>,
    /// In slow motion, the wait before each block. A project that starts with the Pi goes at full
    /// speed.
    pub slow: Option<Duration>,
}

impl From<ZonkError> for Refused {
    /// A reason that is about no block, and that no other project is behind.
    fn from(error: ZonkError) -> Self {
        Self {
            problem: error.into(),
            holder: None,
        }
    }
}

/// Why a project didn't start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// What is wrong, and on which block.
    pub problem: Problem,
    /// The run that has what this project needs.
    pub holder: Option<RunId>,
}

struct Shared {
    state: Mutex<State>,
    /// Signals the end of a run.
    ended: Condvar,
    /// Everyone who follows what runs do.
    listeners: Mutex<Vec<Listener>>,
    /// Counts changes to what every page sees of `state`: which projects run, and the phase each
    /// is in.
    changes: Changes,
    /// Counts changes to what the pages of one project see of its run, for each project that
    /// has someone waiting.
    shows: Mutex<BTreeMap<String, Changes>>,
    /// Told when a run ends with an output that may still be on.
    not_safe: Box<dyn Fn() + Send + Sync>,
}

/// Someone who follows what runs do.
struct Listener {
    events: SyncSender<Event>,
    /// How many events it didn't get since the last one it did, because it was too far behind.
    missed: u64,
}

#[derive(Default)]
struct State {
    runs: BTreeMap<RunId, Active>,
    /// The end of each project's last run.
    last: BTreeMap<String, Live>,
    newest: RunId,
}

struct Active {
    project: String,
    name: String,
    uses: Vec<Lease>,
    ask: Sender<Ask>,
    live: Live,
    /// When its thread last showed something.
    heard: Instant,
    /// What it runs, to know whether changed blocks would do something else.
    program: Program,
}

/// What a change to a project's blocks did to its run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edited {
    /// The project wasn't running.
    NotRunning,
    /// The blocks still do what is running, such as when a stack was only moved.
    Same,
    /// The blocks do something else now, so the run was asked to stop.
    Stopped,
}

impl Runner {
    /// Gets ready to run projects. Without a board, starting one says what is wrong with it.
    /// `not_safe` is called, on the run's thread and with nothing locked, when a run ends with an
    /// output that may still be on. It is called even if every listener is behind.
    #[must_use]
    pub fn new(
        board: Result<Arc<dyn Board>, ZonkError>,
        modules: Modules,
        sockets: &Sockets,
        not_safe: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            board,
            catalog: modules.catalog(sockets),
            modules,
            shared: Arc::new(Shared {
                state: Mutex::default(),
                ended: Condvar::new(),
                listeners: Mutex::default(),
                changes: Changes::new(),
                shows: Mutex::default(),
                not_safe: Box::new(not_safe),
            }),
            starting: Mutex::new(()),
            threads: Mutex::default(),
        }
    }

    /// A way to follow what runs do from now on: every event of every run, in order. Any number
    /// can listen, and each gets every event. One that falls [`LISTENER_LIMIT`] events behind
    /// misses the ones after, which are counted in Zonk's own log; the projects keep running.
    #[must_use]
    pub fn listen(&self) -> Receiver<Event> {
        self.listen_behind(LISTENER_LIMIT)
    }

    /// [`Runner::listen`], for a listener that may only fall this far behind.
    #[must_use]
    pub fn listen_behind(&self, limit: usize) -> Receiver<Event> {
        let (events, heard) = sync_channel(limit);
        lock(&self.shared.listeners).push(Listener { events, missed: 0 });
        heard
    }

    /// Runs a project, in place of its run that is going on. If it can't start, nothing changes.
    pub fn start(&self, request: Request<'_>) -> Result<RunId, Refused> {
        let _one_at_a_time = lock(&self.starting);
        let program =
            Program::read(request.workspace, &self.catalog).map_err(|problem| Refused {
                problem,
                holder: None,
            })?;
        let board = self
            .board
            .as_ref()
            .map_err(|error| refused(error.clone()))?;
        let names: Vec<String> = program
            .devices
            .iter()
            .map(|device| self.name_of(&device.module))
            .collect();
        let uses = self.leases(&program);
        let before = self.check_leases(request.project, &uses)?;
        if let Some(before) = before {
            self.stop(before, StoppedBy::Restart, request.caller);
            self.wait_for_end(Some(before)).map_err(refused)?;
        }
        let parts = program.devices.clone();
        let devices = Connected::new(&parts, &self.modules, &**board).map_err(refused)?;
        let (ask, asked) = channel();
        let id = {
            let mut state = self.shared.state();
            state.newest = state.newest.next();
            let id = state.newest;
            state.last.remove(request.project);
            state.runs.insert(
                id,
                Active {
                    project: request.project.to_owned(),
                    name: request.name.to_owned(),
                    uses,
                    ask,
                    live: Live::new(id),
                    heard: Instant::now(),
                    program: program.clone(),
                },
            );
            id
        };
        self.shared.changed(request.project, Wakes::Everyone);
        self.shared.tell(Event {
            project: request.project.to_owned(),
            entry: Entry {
                seconds: 0.0,
                when: Stamp::now(),
                kind: EntryKind::Started,
                text: request.by.words().into(),
                detail: Some(format!("started by {}", request.caller)),
                block: None,
            },
        });
        let mut run = Run::new(program, request.seed);
        run.set_breakpoints(request.breakpoints.clone());
        run.set_slow(request.slow);
        if request.by == StartedBy::Step {
            run.pause();
        }
        let mut job = Job {
            project: request.project.to_owned(),
            run,
            parts,
            names,
            devices,
            asked,
        };
        let shared = Arc::clone(&self.shared);
        let spawned = thread::Builder::new()
            .name(format!("project-{id}"))
            .spawn(move || {
                let ending = Ending { shared, id };
                job.work(&ToPages {
                    shared: &ending.shared,
                    id,
                });
                // The sockets are free before the lease ends, so the next project can take them.
                // If giving one back panics, the lease still ends as `ending` is dropped.
                drop(job);
            });
        match spawned {
            Ok(thread) => {
                let mut threads = lock(&self.threads);
                threads.retain(|thread| !thread.is_finished());
                threads.push(thread);
                Ok(id)
            }
            Err(error) => {
                tracing::error!(%error, "a project's thread couldn't start");
                self.shared.end(id);
                let why = Broke::NoThread(error.to_string());
                Err(refused(RunError::RunBroke { why }.into()))
            }
        }
    }

    /// What a project would use if it ran, without running it.
    pub fn uses(&self, workspace: &str) -> Result<Vec<Lease>, Problem> {
        Ok(self.leases(&Program::read(workspace, &self.catalog)?))
    }

    /// Asks one run to stop. Does nothing if it has ended.
    pub fn stop(&self, run: RunId, by: StoppedBy, caller: &Caller) {
        self.ask(run, Ask::Stop(by, caller.clone()));
    }

    /// Does one block of a run and pauses before the next. Pauses a run that isn't going step by
    /// step yet. Does nothing if it has ended.
    pub fn step(&self, run: RunId) {
        self.ask(run, Ask::Step);
    }

    /// Like [`Runner::step`], but a function the next block uses runs whole. Does nothing if it
    /// has ended.
    pub fn step_over(&self, run: RunId) {
        self.ask(run, Ask::StepOver);
    }

    /// Runs to the end of the function the next block is in, and pauses after the block that
    /// used it. Does nothing if it has ended.
    pub fn step_out(&self, run: RunId) {
        self.ask(run, Ask::StepOut);
    }

    /// Runs on until the next breakpoint. Does nothing if it has ended.
    pub fn keep_going(&self, run: RunId) {
        self.ask(run, Ask::KeepGoing);
    }

    /// Pauses every stack of a run before its next block. Does nothing if it has ended.
    pub fn pause(&self, run: RunId) {
        self.ask(run, Ask::Pause);
    }

    /// Sets the blocks a run pauses before. Does nothing if it has ended.
    pub fn set_breakpoints(&self, run: RunId, blocks: BTreeSet<String>) {
        self.ask(run, Ask::Breakpoints(blocks));
    }

    /// Puts a run in slow motion, waiting this long before each block, or back to full speed.
    /// Does nothing if it has ended.
    pub fn set_slow(&self, run: RunId, gap: Option<Duration>) {
        self.ask(run, Ask::Slow(gap));
    }

    /// Gives an answer typed in the console to a run's oldest question. Does nothing if it has
    /// ended or nothing asks.
    pub fn answer(&self, run: RunId, text: String) {
        self.ask(run, Ask::Answer(text));
    }

    fn ask(&self, run: RunId, ask: Ask) {
        if let Some(active) = self.shared.state().runs.get(&run) {
            // Nobody listening means it is ending already.
            active.ask.send(ask).unwrap_or_default();
        }
    }

    /// Stops a project's run if its blocks no longer do what it runs. Blocks that can't run at all
    /// stop it too. Moving a stack, or anything else that changes nothing that runs, leaves it.
    #[must_use]
    pub fn stop_if_changed(&self, project: &str, workspace: &str, caller: &Caller) -> Edited {
        let now = Program::read(workspace, &self.catalog).ok();
        let state = self.shared.state();
        let mut runs = state.runs.values();
        let Some(active) = runs.find(|active| active.project == project) else {
            return Edited::NotRunning;
        };
        if now.as_ref() == Some(&active.program) {
            return Edited::Same;
        }
        active
            .ask
            .send(Ask::Stop(StoppedBy::Changed, caller.clone()))
            .unwrap_or_default();
        Edited::Stopped
    }

    /// Gives a running project its new name, so a clash over a socket and the list of runs say
    /// the name the project has now. Does nothing if it isn't running.
    pub fn renamed(&self, project: &str, name: &str) {
        {
            let mut state = self.shared.state();
            let mut runs = state.runs.values_mut();
            let Some(active) = runs.find(|active| active.project == project) else {
                return;
            };
            name.clone_into(&mut active.name);
        }
        self.shared.changed(project, Wakes::Everyone);
    }

    /// Asks every project to stop.
    pub fn stop_everything(&self, by: StoppedBy, caller: &Caller) {
        for active in self.shared.state().runs.values() {
            let stop = Ask::Stop(by, caller.clone());
            active.ask.send(stop).unwrap_or_default();
        }
    }

    /// Stops a project if it is running, and waits until it has.
    pub fn stop_project(
        &self,
        project: &str,
        by: StoppedBy,
        caller: &Caller,
    ) -> Result<(), ZonkError> {
        let Some(run) = self.run_of(project) else {
            return Ok(());
        };
        self.stop(run, by, caller);
        self.wait_for_end(Some(run))
    }

    /// Stops everything and waits until it has. `RunBroke` if something doesn't stop.
    pub fn shut_down(&self) -> Result<(), ZonkError> {
        let _nothing_starts = lock(&self.starting);
        self.stop_everything(StoppedBy::Shutdown, &Caller::Pi);
        self.wait_for_end(None)?;
        // Every run has ended, so each thread is done or about to be.
        for thread in lock(&self.threads).drain(..) {
            // A panic in it was already reported by the panic hook.
            thread.join().unwrap_or_default();
        }
        Ok(())
    }

    /// Whether every running project was heard from lately. One that is stuck can't turn its
    /// outputs off, so only ending the whole program helps.
    #[must_use]
    pub fn is_well(&self) -> bool {
        self.is_well_at(Instant::now())
    }

    fn is_well_at(&self, now: Instant) -> bool {
        let state = self.shared.state();
        let mut runs = state.runs.values();
        runs.all(|active| now.saturating_duration_since(active.heard) < SILENT_LIMIT)
    }

    /// A way to wait until what [`Runner::running`] says changes, instead of asking again and
    /// again: a run starts or ends, or goes into another phase.
    #[must_use]
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.shared.changes.watch()
    }

    /// A way to wait until what [`Runner::live`] says of one project changes. What another
    /// project prints or shows doesn't wake whoever waits here.
    #[must_use]
    pub fn changes_of(&self, project: &str) -> watch::Receiver<u64> {
        let mut shows = lock(&self.shared.shows);
        // Whoever stopped waiting for another project is forgotten here.
        shows.retain(|_, changes| changes.is_watched());
        shows.entry(project.to_owned()).or_default().watch()
    }

    /// Every project that is running, the first one started first.
    ///
    /// A run that has ended is left out, though its thread may still be letting go of its
    /// sockets: its phase already says it is over, and the two must not disagree.
    #[must_use]
    pub fn running(&self) -> Vec<Running> {
        let state = self.shared.state();
        let going = state
            .runs
            .iter()
            .filter(|(_, active)| active.live.phase.active());
        let running = going.map(|(run, active)| Running {
            run: *run,
            project: active.project.clone(),
            name: active.name.clone(),
            phase: active.live.phase,
            uses: active.uses.clone(),
        });
        running.collect()
    }

    /// What a project is doing, or how its last run ended. `None` if it hasn't run.
    #[must_use]
    pub fn live(&self, project: &str) -> Option<Live> {
        let state = self.shared.state();
        let mut active = state.runs.values();
        let active = active.find(|active| active.project == project);
        active
            .map(|active| &active.live)
            .or_else(|| state.last.get(project))
            .cloned()
    }

    /// The modules that projects can use.
    pub const fn modules(&self) -> &Modules {
        &self.modules
    }

    /// Why nothing can run, if the board can't be reached.
    pub fn board_problem(&self) -> Option<&ZonkError> {
        self.board.as_ref().err()
    }

    fn leases(&self, program: &Program) -> Vec<Lease> {
        let mut uses: Vec<Lease> = Vec::new();
        for device in &program.devices {
            if !uses.iter().any(|lease| lease.socket == device.socket) {
                uses.push(Lease {
                    socket: device.socket.clone(),
                    module: self.name_of(&device.module),
                });
            }
        }
        uses
    }

    fn name_of(&self, module: &str) -> String {
        let mut modules = self.modules.modules().iter();
        let found = modules.find(|found| found.id() == module);
        found.map_or_else(|| module.to_owned(), |found| found.name().to_owned())
    }

    fn run_of(&self, project: &str) -> Option<RunId> {
        let state = self.shared.state();
        let mut runs = state.runs.iter();
        runs.find(|(_, active)| active.project == project)
            .map(|(run, _)| *run)
    }

    /// Checks that other projects leave enough free. Returns this project's own run, if any.
    fn check_leases(&self, project: &str, uses: &[Lease]) -> Result<Option<RunId>, Refused> {
        let state = self.shared.state();
        let mut own = None;
        let mut others = 0_usize;
        for (run, active) in &state.runs {
            if active.project == project {
                own = Some(*run);
                continue;
            }
            others = others.saturating_add(1);
            if let Some(lease) = clash(&active.uses, uses) {
                return Err(Refused {
                    problem: Problem::from(ZonkError::from(RunError::SocketLeased {
                        project: active.name.clone(),
                        module: lease.module.clone(),
                        socket: lease.socket.clone(),
                    })),
                    holder: Some(*run),
                });
            }
        }
        if others >= MOST_RUNNING {
            let too_many = RunError::TooManyRunning { most: MOST_RUNNING };
            return Err(refused(too_many.into()));
        }
        Ok(own)
    }

    /// Waits until one run, or every run, has ended.
    fn wait_for_end(&self, run: Option<RunId>) -> Result<(), ZonkError> {
        let going = |state: &mut State| {
            run.map_or(!state.runs.is_empty(), |run| state.runs.contains_key(&run))
        };
        let state = self.shared.state();
        let waited = self
            .shared
            .ended
            .wait_timeout_while(state, STOP_LIMIT, going);
        let (state, limit) = waited.unwrap_or_else(PoisonError::into_inner);
        drop(state);
        if limit.timed_out() {
            Err(RunError::RunBroke {
                why: Broke::DidntStop(STOP_LIMIT),
            }
            .into())
        } else {
            Ok(())
        }
    }
}

/// Ends a run when dropped, even if its thread panics.
struct Ending {
    shared: Arc<Shared>,
    id: RunId,
}

impl Drop for Ending {
    fn drop(&mut self) {
        self.shared.end(self.id);
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn tell(&self, event: Event) {
        // Nobody listening means Zonk is ending, and its log with it.
        lock(&self.listeners).retain_mut(|listener| listener.hear(&event));
    }

    fn end(&self, run: RunId) {
        let mut state = self.state();
        let ended = state.runs.remove(&run).map(|active| {
            state.last.insert(active.project.clone(), active.live);
            active.project
        });
        drop(state);
        match ended {
            Some(project) => self.changed(&project, Wakes::Everyone),
            None => self.changes.changed(),
        }
        self.ended.notify_all();
    }

    /// Wakes whoever waits for a change to one project's run, and with [`Wakes::Everyone`],
    /// whoever waits for a change to the list of runs.
    fn changed(&self, project: &str, wakes: Wakes) {
        if let Some(changes) = lock(&self.shows).get(project) {
            changes.changed();
        }
        if wakes == Wakes::Everyone {
            self.changes.changed();
        }
    }
}

/// Who a change to a run is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wakes {
    /// The pages of its project: it printed a line, or other blocks are busy.
    ItsPages,
    /// Every page, because every page lists the runs and their phases.
    Everyone,
}

/// Passes what one run says to the pages and the logs.
struct ToPages<'a> {
    shared: &'a Shared,
    id: RunId,
}

impl Audience for ToPages<'_> {
    fn show(&self, change: &mut dyn FnMut(&mut Live) -> bool) {
        let mut state = self.shared.state();
        let Some(active) = state.runs.get_mut(&self.id) else {
            return;
        };
        let phase = active.live.phase;
        let changed = change(&mut active.live);
        active.heard = Instant::now();
        let wakes = if active.live.phase == phase {
            Wakes::ItsPages
        } else {
            Wakes::Everyone
        };
        if !changed && wakes == Wakes::ItsPages {
            return;
        }
        let project = active.project.clone();
        drop(state);
        self.shared.changed(&project, wakes);
    }

    fn tell(&self, event: Event) {
        self.shared.tell(event);
    }

    fn not_safe(&self) {
        (self.shared.not_safe)();
    }
}

impl Listener {
    /// Gives it an event without waiting for it. Returns whether it is still listening.
    fn hear(&mut self, event: &Event) -> bool {
        match self.events.try_send(event.clone()) {
            Ok(()) => {
                if self.missed > 0 {
                    tracing::warn!(missed = self.missed, "a listener caught up again");
                    self.missed = 0;
                }
                true
            }
            Err(TrySendError::Full(_)) => {
                if self.missed == 0 {
                    tracing::warn!("a listener is too far behind, so it misses what runs do");
                }
                self.missed = self.missed.saturating_add(1);
                true
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
}

/// The first thing one project has that another wants too, if they can't both run. Two projects
/// clash when they use the same socket, whatever module each has in it.
#[must_use]
pub fn clash<'a>(taken: &'a [Lease], wanted: &[Lease]) -> Option<&'a Lease> {
    let mut taken = taken.iter();
    taken.find(|lease| wanted.iter().any(|want| want.socket == lease.socket))
}

fn refused(error: ZonkError) -> Refused {
    Refused {
        problem: error.into(),
        holder: None,
    }
}

#[cfg(test)]
mod tests;
