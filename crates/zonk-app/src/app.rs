//! What Zonk does for whoever is using it: projects are opened, saved, run and stopped, taken
//! back to a checkpoint, and set to start with the Pi. There is no web server here. The editor's
//! server, and any other program, asks through [`App`].

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde_json::value::RawValue;
use zonk_errors::ZonkError;
use zonk_runner::{
    Broke, Caller, Edited, Refused, Request, RunError, RunOf, Runner, StartedBy, StoppedBy, clash,
};
use zonk_store::{Checkpoint, Entry, EntryKind, Kind, Project, ProjectId, Stamp, Store, Summary};
use zonk_util::sync::{Changes, Watch, lock};
use zonk_wire::{
    Lease, RunId,
    api::{Editor, PageId},
    messages::{Seen, SeenProject},
};

use crate::AppError;

/// How the page that starts a run wants it: where it pauses, and how slowly it goes. A project
/// that starts with the Pi has neither.
#[derive(Debug, Default)]
pub struct Watching {
    /// The blocks to pause before.
    pub breakpoints: BTreeSet<String>,
    /// In slow motion, the wait before each block.
    pub slow: Option<Duration>,
}

/// A page pings every 3 seconds. One that hasn't been heard from for this long is gone: its
/// connection closes, and it no longer holds its project.
pub const PAGE_GONE: Duration = Duration::from_secs(10);
/// The most lines of a project's log that a page or a saved file gets, the newest ones.
const MOST_LOG_LINES: usize = 1_000;
/// The name of a checkpoint that someone asked for without naming it.
const SAVED_BY_YOU: &str = "Saved by you";

/// What may keep projects from starting with the Pi, in words for a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Warning {
    /// The warning, if there is one.
    pub words: Option<String>,
    /// Whether it is about two projects wanting the same socket.
    pub clash: bool,
}

impl From<Option<ZonkError>> for Warning {
    fn from(warning: Option<ZonkError>) -> Self {
        let clash = matches!(
            warning.as_ref().and_then(ZonkError::downcast_ref),
            Some(AppError::StartClash { .. } | AppError::StartBlocked { .. })
        );
        Self {
            words: warning.map(|warning| warning.message()),
            clash,
        }
    }
}

/// Something a page asks a run to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunAction {
    /// To stop.
    Stop,
    /// To pause every stack before its next block.
    Pause,
    /// To do one block and pause.
    Step,
    /// Like `Step`, but a function the block uses runs whole.
    StepOver,
    /// To run to the end of the function the next block is in, and pause after it.
    StepOut,
    /// To run on until the next breakpoint.
    KeepGoing,
}

/// A project that starts with the Pi.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    /// Its ID.
    pub id: ProjectId,
    /// Its name.
    pub name: String,
    /// What would keep it from starting.
    pub problem: Option<ZonkError>,
    /// The earlier project that would have one of its sockets.
    pub blocked_by: Option<ProjectId>,
}

/// What the app needs to start.
pub struct Setup {
    /// The projects.
    pub store: Arc<Store>,
    /// What runs the projects.
    pub runner: Runner,
    /// What went wrong before the app started, for the status page.
    pub problems: Vec<ZonkError>,
}

/// What Zonk does for whoever is using it.
///
/// Lock order: a project's turn, then the store's and the runner's locks, then `pages`. `turns`
/// is held only for a moment, with no other lock.
pub struct App {
    store: Arc<Store>,
    runner: Runner,
    /// Each project's turn to start or to be deleted, for the projects that someone is starting
    /// or deleting now. They take turns, so a project that is deleted is never left running.
    turns: Mutex<BTreeMap<ProjectId, Arc<Mutex<()>>>>,
    /// What went wrong while starting.
    problems: Mutex<Vec<ZonkError>>,
    pages: Mutex<Pages>,
    /// Counts each change to who has which project open and which version ran.
    changes: Changes,
    /// How many times pages have looked at what they see.
    #[cfg(any(test, feature = "test-fixtures"))]
    looks: std::sync::atomic::AtomicU64,
    /// What a test does at a point where a start or a delete could be held up.
    #[cfg(test)]
    hold_up: Mutex<Option<HoldUp>>,
}

/// Where a test may hold up a start or a delete, to see what else waits for it.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Between {
    /// A run has read the project and not yet started it.
    ReadAndStart,
    /// A delete has stopped the project and not yet moved it to the trash.
    StopAndTrash,
}

#[cfg(test)]
type HoldUp = Arc<dyn Fn(Between) + Send + Sync>;

#[derive(Default)]
struct Pages {
    /// The page that may change each project, and when it was last heard from.
    editing: BTreeMap<ProjectId, (PageId, Instant)>,
    /// The revision each project had when it was last run.
    ran: BTreeMap<ProjectId, u64>,
}

impl App {
    /// Puts the parts together. What is wrong with the board, the module files and the projects
    /// joins the problems it was given.
    #[must_use]
    pub fn new(setup: Setup) -> Self {
        let mut problems = setup.problems;
        problems.extend(setup.runner.board_problem().cloned());
        let modules = setup.runner.modules();
        problems.extend(modules.problems().iter().cloned().map(ZonkError::from));
        problems.extend(setup.store.problems());
        Self {
            store: setup.store,
            runner: setup.runner,
            turns: Mutex::default(),
            problems: Mutex::new(problems),
            pages: Mutex::default(),
            changes: Changes::new(),
            #[cfg(any(test, feature = "test-fixtures"))]
            looks: std::sync::atomic::AtomicU64::new(0),
            #[cfg(test)]
            hold_up: Mutex::default(),
        }
    }

    /// Adds problems found after the app was made, for the status page.
    pub fn note_problems(&self, found: impl IntoIterator<Item = ZonkError>) {
        lock(&self.problems).extend(found);
    }

    /// What the board and the module files are, for whoever draws the blocks.
    #[must_use]
    pub fn runner(&self) -> &Runner {
        &self.runner
    }

    /// How many times pages have looked at what they see.
    #[cfg(any(test, feature = "test-fixtures"))]
    #[must_use]
    pub fn looks(&self) -> u64 {
        self.looks.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Every project, as My projects lists them.
    pub fn projects(&self) -> Vec<Summary> {
        self.store.list()
    }

    /// Makes a project, empty unless it is given blocks.
    pub fn create(&self, name: &str, workspace: Option<&str>) -> Result<Project, ZonkError> {
        self.store.create(name, workspace.unwrap_or("{}"))
    }

    /// Makes a copy of a project as it was last saved. Any page may, whoever is changing the
    /// project, because nothing of the project changes.
    pub fn duplicate(&self, id: &ProjectId, name: &str) -> Result<Project, ZonkError> {
        self.store.duplicate(id, name)
    }

    /// A project as a file to keep or to hand to someone: its name and its blocks as they were
    /// last saved. Any page may, because nothing of the project changes. A pathway reads such a
    /// file as a starter project.
    pub fn as_file(&self, id: &ProjectId) -> Result<(String, String), ZonkError> {
        let project = self.store.get(id)?;
        let name = serde_json::Value::String(project.name.clone());
        let text = format!(
            "{{\"name\":{name},\"workspace\":{}}}\n",
            project.workspace.get()
        );
        Ok((project.name, text))
    }

    /// Gives a project a new name, if this page may change it. A run of it goes on under the new
    /// name.
    pub fn rename(&self, id: &ProjectId, page: &PageId, name: &str) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        self.store.rename(id, name)?;
        if let Some(kept) = self.store.summary(id) {
            self.runner.renamed(&RunOf::Project(id.clone()), &kept.name);
        }
        Ok(())
    }

    /// A project's checkpoints.
    pub fn checkpoints(&self, id: &ProjectId) -> Result<Vec<Checkpoint>, ZonkError> {
        self.store.checkpoints(id)
    }

    /// Makes a checkpoint because someone asked for one. It is kept like a named one, so it gets
    /// a name even if they gave none. Returns its number. Any page may, whoever is changing the
    /// project, because it only adds a copy and the project stays as it is.
    pub fn checkpoint(&self, id: &ProjectId, name: Option<&str>) -> Result<u64, ZonkError> {
        let name = name.filter(|name| !name.trim().is_empty());
        let name = name.unwrap_or(SAVED_BY_YOU);
        self.store.checkpoint(id, Kind::Asked, Some(name))
    }

    /// Takes a project back to a checkpoint, if this page may change it.
    pub fn go_back(&self, id: &ProjectId, page: &PageId, number: u64) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        let project = self.store.go_back(id, number)?;
        self.ran_or_stopped(id, page, project.workspace.get(), project.revision);
        Ok(())
    }

    /// After a project's blocks changed: what runs is always what the blocks say, so blocks that
    /// do something else stop the run. Blocks that were only moved still do what runs, so pages
    /// say it is the newest version.
    fn ran_or_stopped(&self, id: &ProjectId, page: &PageId, workspace: &str, revision: u64) {
        let by = Caller::Page(page.clone());
        let of = RunOf::Project(id.clone());
        if self.runner.stop_if_changed(&of, workspace, &by) == Edited::Same {
            self.pages().ran.insert(id.clone(), revision);
            self.changes.changed();
        }
    }

    /// The projects in the trash.
    pub fn deleted(&self) -> Result<Vec<Summary>, ZonkError> {
        self.store.deleted()
    }

    /// Removes a deleted project for good. It can't be taken back out after this.
    pub fn remove_deleted(&self, id: &ProjectId) -> Result<(), ZonkError> {
        self.store.remove_deleted(id)
    }

    /// Removes every deleted project for good.
    pub fn empty_trash(&self) -> Result<(), ZonkError> {
        self.store.empty_trash().map(drop)
    }

    /// Takes a project back out of the trash.
    pub fn restore(&self, id: &ProjectId) -> Result<Summary, ZonkError> {
        self.store.undelete(id)
    }

    /// The newest lines of a project's log.
    pub fn log(&self, id: &ProjectId) -> Result<Vec<Entry>, ZonkError> {
        self.store.newest_lines(id, MOST_LOG_LINES)
    }

    /// The newest lines of a project's log as a text file to keep, with the detail for whoever
    /// is looking for the cause.
    pub fn log_text(&self, id: &ProjectId) -> Result<String, ZonkError> {
        Ok(self.log(id)?.iter().map(as_text).collect())
    }

    /// Changes where a run pauses.
    pub fn set_breakpoints(&self, run: RunId, blocks: BTreeSet<String>) {
        self.runner.set_breakpoints(run, blocks);
    }

    /// Changes how slowly a run goes: the wait before each block, or none for full speed.
    pub fn set_slow(&self, run: RunId, gap: Option<Duration>) {
        self.runner.set_slow(run, gap);
    }

    /// Gives a run the answer typed for the oldest question it asked.
    pub fn give_answer(&self, run: RunId, text: String) {
        self.runner.answer(run, text);
    }

    /// Asks a run to do something. A run that has ended has nothing to do.
    pub fn ask(&self, run: RunId, action: RunAction, caller: &Caller) {
        let runner = &self.runner;
        match action {
            RunAction::Stop => runner.stop(run, StoppedBy::Stop, caller),
            RunAction::Pause => runner.pause(run),
            RunAction::Step => runner.step(run),
            RunAction::StepOver => runner.step_over(run),
            RunAction::StepOut => runner.step_out(run),
            RunAction::KeepGoing => runner.keep_going(run),
        }
    }

    /// Stops every project that runs.
    pub fn stop_everything(&self, caller: &Caller) {
        self.runner
            .stop_everything(StoppedBy::StopEverything, caller);
    }

    /// What went wrong while starting, with the detail, because whoever reads it has to fix it.
    pub fn problems(&self) -> Vec<(String, String)> {
        let problems = lock(&self.problems);
        problems
            .iter()
            .map(|problem| (problem.message(), problem.to_string()))
            .collect()
    }

    /// Starts every project that is set to run when the Pi turns on. The status page and the
    /// project's log say why one doesn't.
    pub fn start_projects(&self) {
        for project in self.store.starting_with_pi() {
            if let Err(reason) = self.start_last_run(&project.id) {
                self.note_not_started(
                    &project.id,
                    AppError::NotStarted {
                        project: project.name,
                        reason,
                    }
                    .into(),
                );
            }
        }
    }

    /// Says which projects would have started, because one of them may be what ended Zonk.
    pub fn skip_projects(&self) {
        let projects = self.store.starting_with_pi();
        let names: Vec<&str> = projects.iter().map(|found| found.name.as_str()).collect();
        let names = match &names[..] {
            [] => return,
            [first] => (*first).to_owned(),
            [first @ .., last] => format!("{} and {last}", first.join(", ")),
        };
        let skipped = ZonkError::from(AppError::StartsSkipped { projects: names });
        tracing::warn!(error = %skipped, "starting without projects");
        for project in &projects {
            self.write_in_log(&project.id, &skipped);
        }
        lock(&self.problems).push(skipped);
    }

    fn note_not_started(&self, id: &ProjectId, error: ZonkError) {
        tracing::warn!(%error, "a project didn't start with the Pi");
        self.write_in_log(id, &error);
        lock(&self.problems).push(error);
    }

    fn write_in_log(&self, id: &ProjectId, error: &ZonkError) {
        let entry = Entry {
            seconds: 0.0,
            when: Stamp::now(),
            kind: EntryKind::Problem,
            text: error.message(),
            detail: Some(error.to_string()),
            block: None,
        };
        if let Err(error) = self.store.write_line(id, entry) {
            tracing::error!(%error, %id, "a log couldn't be written");
        }
    }

    fn start_last_run(&self, id: &ProjectId) -> Result<(), ZonkError> {
        let ran = self.in_turn(id, || {
            let ran = self.store.last_run(id)?;
            self.start(
                &RunOf::Project(id.clone()),
                &ran.name,
                ran.workspace.get(),
                StartedBy::Pi,
                &Caller::Pi,
                &Watching::default(),
            )
            .map_err(|refused| refused.problem.error)?;
            Ok::<_, ZonkError>(ran)
        })?;
        // Pages say so if the blocks have changed since.
        if self.store.get(id)?.workspace.get() == ran.workspace.get() {
            self.pages().ran.insert(id.clone(), ran.revision);
            self.changes.changed();
        }
        Ok(())
    }

    /// Switches "Run when the Pi turns on", if this page may change the project: the switch is
    /// the project's own, like its name. Returns what may keep it, or another project that starts
    /// with the Pi, from starting.
    pub fn set_start_with_pi(
        &self,
        id: &ProjectId,
        page: &PageId,
        on: bool,
    ) -> Result<Warning, ZonkError> {
        self.check_editor(id, page)?;
        self.store.set_start_with_pi(id, on)?;
        let warning = if on { self.start_warning(id) } else { None };
        Ok(warning.into())
    }

    /// The projects that start with the Pi, in order, and what would keep each from starting. A
    /// project that starts gets its sockets, and later ones can't have them.
    pub fn starts(&self) -> Vec<Start> {
        let mut taken: Vec<(&Summary, Vec<Lease>)> = Vec::new();
        let starting = self.store.starting_with_pi();
        let mut starts = Vec::new();
        for project in &starting {
            let wanted = self.store.last_run(&project.id).and_then(|ran| {
                let uses = self.runner.uses(ran.workspace.get());
                uses.map_err(|refused| refused.error)
            });
            let (problem, blocked_by) = match wanted {
                Err(error) => (Some(error), None),
                Ok(wanted) => {
                    let mut clashes = taken.iter().filter_map(|(first, leases)| {
                        clash(leases, &wanted).map(|lease| (lease, *first))
                    });
                    if let Some((lease, first)) = clashes.next() {
                        let clash = ZonkError::from(AppError::StartClash {
                            project: first.name.clone(),
                            module: lease.module.clone(),
                            socket: lease.socket.clone(),
                        });
                        (Some(clash), Some(first.id.clone()))
                    } else {
                        taken.push((project, wanted));
                        (None, None)
                    }
                }
            };
            starts.push(Start {
                id: project.id.clone(),
                name: project.name.clone(),
                problem,
                blocked_by,
            });
        }
        starts
    }

    /// What keeps a project that starts with the Pi from starting, or else a later project that it
    /// keeps from starting.
    fn start_warning(&self, id: &ProjectId) -> Option<ZonkError> {
        let starts = self.starts();
        let own = starts.iter().find(|start| start.id == *id);
        if let Some(problem) = own.and_then(|start| start.problem.clone()) {
            return Some(problem);
        }
        let blocked = starts
            .into_iter()
            .find(|start| start.blocked_by.as_ref() == Some(id))?;
        // Only a clash over a socket is this project's doing. Any other problem the later project
        // has is its own, and it shows on that project instead.
        let problem = blocked.problem?;
        let Some(AppError::StartClash { module, socket, .. }) = problem.downcast_ref() else {
            return None;
        };
        Some(ZonkError::from(AppError::StartBlocked {
            project: blocked.name,
            module: module.clone(),
            socket: socket.clone(),
        }))
    }

    /// Changes the order that projects start in when the Pi turns on.
    pub fn set_start_order(&self, ids: &[ProjectId]) -> Result<Vec<Start>, ZonkError> {
        self.store.set_start_order(ids)?;
        Ok(self.starts())
    }

    /// Opens a project in a page. Returns it, and whether the page may change it.
    pub fn open(
        &self,
        id: &ProjectId,
        page: &PageId,
        take_over: bool,
    ) -> Result<(Project, Editor), ZonkError> {
        let mut editor = self.editor(id, page);
        if take_over && editor == Editor::SomeoneElse {
            self.store.checkpoint(id, Kind::Before, None)?;
            editor = Editor::Nobody;
        }
        let project = self.store.get(id)?;
        if editor == Editor::Nobody {
            let holder = (page.clone(), Instant::now());
            self.pages().editing.insert(id.clone(), holder);
            self.changes.changed();
            editor = Editor::You;
        }
        Ok((project, editor))
    }

    /// Lets others change the project that this page had open.
    pub fn close(&self, id: &ProjectId, page: &PageId) {
        let mut pages = self.pages();
        if pages
            .editing
            .get(id)
            .is_some_and(|(holder, _)| holder == page)
        {
            pages.editing.remove(id);
            drop(pages);
            self.changes.changed();
        }
    }

    fn editor(&self, id: &ProjectId, page: &PageId) -> Editor {
        match self.pages().editing.get(id) {
            Some((holder, _)) if holder == page => Editor::You,
            Some((_, heard)) if heard.elapsed() < PAGE_GONE => Editor::SomeoneElse,
            // Nobody has it open, or the page that had it has gone quiet.
            Some(_) | None => Editor::Nobody,
        }
    }

    /// Notes that a page is still there.
    pub fn heard_from(&self, id: &ProjectId, page: &PageId) {
        if let Some((holder, heard)) = self.pages().editing.get_mut(id)
            && holder == page
        {
            *heard = Instant::now();
        }
    }

    /// Checks that a page may change a project. A page that lost its connection for a while may
    /// go on, unless someone else started in the meantime.
    ///
    /// The rule: a page that is only looking, because another page edits the project, may do
    /// anything that leaves the project's blocks, its name and its "Run when the Pi turns on"
    /// switch as they are. So saving, renaming, going back to a checkpoint, deleting and the
    /// switch ask here first. Running, stopping, making a checkpoint, duplicating and saving to
    /// a file don't, and neither does the start order, which belongs to no single project.
    pub fn check_editor(&self, id: &ProjectId, page: &PageId) -> Result<(), ZonkError> {
        match self.editor(id, page) {
            Editor::SomeoneElse => Err(AppError::OpenElsewhere.into()),
            Editor::You | Editor::Nobody => Ok(()),
        }
    }

    /// Saves a page's blocks. If the page may not change the project, they become a checkpoint.
    pub fn save(
        &self,
        id: &ProjectId,
        page: &PageId,
        revision: u64,
        workspace: &RawValue,
    ) -> Result<u64, ZonkError> {
        if let Err(error) = self.check_editor(id, page) {
            self.store.keep_aside(id, workspace.get())?;
            return Err(error);
        }
        let saved = self.store.save(id, revision, workspace.get())?;
        self.ran_or_stopped(id, page, workspace.get(), saved);
        Ok(saved)
    }

    /// Runs the version that is on disk, as the page watching it asks. Also gives what may keep
    /// it, or another project, from starting with the Pi, if it starts with the Pi. Any page may,
    /// whoever is changing the project: a project keeps running after its page closes, so any
    /// page may start or stop it. The version it marks to start with the Pi is the saved one,
    /// which only the page that edits can change.
    pub fn run(
        &self,
        id: &ProjectId,
        by: StartedBy,
        caller: &Caller,
        watching: &Watching,
    ) -> Result<(RunId, Warning), Refused> {
        let (project, run) = self.in_turn(id, || {
            let project = self.store.get(id)?;
            #[cfg(test)]
            self.held_up(Between::ReadAndStart);
            let workspace = project.workspace.get();
            let of = RunOf::Project(id.clone());
            let run = self.start(&of, &project.name, workspace, by, caller, watching)?;
            Ok::<_, Refused>((project, run))
        })?;
        self.pages().ran.insert(id.clone(), project.revision);
        self.changes.changed();
        if by == StartedBy::Step {
            // Someone looking for a mistake doesn't want the Pi to start with this version.
            return Ok((run, Warning::default()));
        }
        // Its blocks run whether or not the copy can be kept, for example in a newer Zonk's file.
        if let Err(error) = self.store.mark_run(&project) {
            tracing::warn!(%error, %id, "the version that ran wasn't kept");
        }
        let warning = project
            .start_with_pi
            .then(|| self.start_warning(id))
            .flatten();
        Ok((run, warning.into()))
    }

    /// Plays some notes on a buzzer, for the tune grid.
    pub fn try_tune(
        &self,
        page: &PageId,
        block: &str,
        socket: &str,
        notes: &str,
        tempo: f64,
    ) -> Result<RunId, Refused> {
        let play = serde_json::json!({
            "type": block, "id": "play", "fields": { "SOCKET": socket, "TUNE": "tune" },
        });
        let tempo = serde_json::json!({
            "type": "zonk_set_tempo", "id": "tempo", "next": { "block": play },
            "inputs": { "TEMPO": { "block":
                { "type": "zonk_number", "id": "n", "fields": { "NUM": tempo } } } },
        });
        let workspace = serde_json::json!({
            "blocks": { "blocks": [
                { "type": "zonk_when_started", "id": "top", "next": { "block": tempo } },
            ] },
            "zonk_tunes": [{ "id": "tune", "name": "this tune", "notes": notes }],
        });
        let of = RunOf::Tune(page.clone());
        let workspace = workspace.to_string();
        let none = Watching::default();
        let caller = Caller::Page(page.clone());
        let by = StartedBy::Zonk;
        self.start(&of, "A tune", &workspace, by, &caller, &none)
    }

    /// Stops the tune that this page is trying out.
    pub fn stop_tune(&self, page: &PageId) -> Result<(), ZonkError> {
        let of = RunOf::Tune(page.clone());
        let caller = Caller::Page(page.clone());
        self.runner.stop_project(&of, StoppedBy::Stop, &caller)
    }

    fn start(
        &self,
        of: &RunOf,
        name: &str,
        workspace: &str,
        by: StartedBy,
        caller: &Caller,
        watching: &Watching,
    ) -> Result<RunId, Refused> {
        let mut seed = [0; 8];
        getrandom::fill(&mut seed).map_err(|error| {
            tracing::error!(%error, "no random numbers");
            let why = Broke::NoRandom(error.to_string());
            Refused {
                problem: ZonkError::from(RunError::RunBroke { why }).into(),
                holder: None,
            }
        })?;
        self.runner.start(Request {
            of,
            name,
            workspace,
            by,
            caller,
            seed: u64::from_be_bytes(seed),
            breakpoints: &watching.breakpoints,
            slow: watching.slow,
        })
    }

    /// Stops a project if it is running, then moves it to the trash. A run of it that someone
    /// starts meanwhile waits, and then finds no project.
    pub fn delete(&self, id: &ProjectId, page: &PageId) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        let caller = Caller::Page(page.clone());
        self.in_turn(id, || {
            let of = RunOf::Project(id.clone());
            self.runner.stop_project(&of, StoppedBy::Deleted, &caller)?;
            #[cfg(test)]
            self.held_up(Between::StopAndTrash);
            self.store.delete(id)
        })
    }

    /// Does something in a project's turn, after any start or delete of the project that came
    /// first. Other projects don't wait.
    fn in_turn<T>(&self, id: &ProjectId, work: impl FnOnce() -> T) -> T {
        let turn = Arc::clone(lock(&self.turns).entry(id.clone()).or_default());
        let done = {
            let _turn = lock(&turn);
            work()
        };
        let mut turns = lock(&self.turns);
        // Only the map and this copy are left when nobody else is waiting for a turn, because
        // each copy is taken with the map held.
        if Arc::strong_count(&turn) == 2 {
            turns.remove(id);
        }
        done
    }

    /// What one page should see now.
    pub fn seen(&self, page: &PageId, project: Option<&str>) -> Seen {
        #[cfg(any(test, feature = "test-fixtures"))]
        self.looks
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let asked = project.map(String::from);
        let project = project.and_then(|id| {
            let id: ProjectId = id.parse().ok()?;
            let id = &id;
            let summary = self.store.summary(id)?;
            Some(SeenProject {
                revision: summary.revision,
                name: summary.name,
                start_with_pi: summary.start_with_pi,
                editor: self.editor(id, page),
                ran_revision: self.pages().ran.get(id).copied(),
                live: self.runner.live(&RunOf::Project(id.clone())),
                log_lines: self.store.lines_added(id),
                id: summary.id.as_str().to_owned(),
            })
        });
        Seen {
            version: None,
            running: self.runner.running(),
            asked,
            project,
        }
    }

    /// Whether every running project is getting its turns.
    #[must_use]
    pub fn is_well(&self) -> bool {
        self.runner.is_well()
    }

    /// Stops everything that runs, for when Zonk ends.
    pub fn shut_down(&self) -> Result<(), ZonkError> {
        self.runner.shut_down()
    }

    /// Ways to wait until what every page sees may have changed: which projects run and their
    /// phases, the projects, and who has each one open. See [`Self::run_changes`] for the rest
    /// of what a run does.
    pub fn changes(&self) -> [Watch; 3] {
        [
            self.runner.changes(),
            self.store.changes(),
            self.changes.watch(),
        ]
    }

    /// A way to wait until what a page sees of one project's run may have changed. Another
    /// project's run doesn't wake whoever waits here.
    pub fn run_changes(&self, id: &ProjectId) -> Watch {
        self.runner.changes_of(&RunOf::Project(id.clone()))
    }

    /// A way to wait until one project's log has had another line, which only its own pages
    /// show.
    pub fn log_changes(&self, id: &ProjectId) -> Watch {
        self.store.log_changes(id)
    }

    fn pages(&self) -> MutexGuard<'_, Pages> {
        lock(&self.pages)
    }

    /// Does what a test asked for at this point, if anything.
    #[cfg(test)]
    fn held_up(&self, at: Between) {
        let hold_up = lock(&self.hold_up).clone();
        if let Some(hold_up) = hold_up {
            hold_up(at);
        }
    }

    /// The projects, for tests.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// Pretends that a page went silent a while ago.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn lose_page(&self, id: &ProjectId) {
        let long_ago = Instant::now().checked_sub(PAGE_GONE);
        if let Some((_, heard)) = self.pages().editing.get_mut(id) {
            *heard = long_ago.unwrap_or(*heard);
        }
    }
}

/// One line of a log file, with the detail for whoever is looking for the cause.
fn as_text(entry: &Entry) -> String {
    let detail = entry
        .detail
        .as_deref()
        .map(|detail| format!("  [{detail}]"));
    format!(
        "{:>10.2} s  {}{}\n",
        entry.seconds,
        entry.text,
        detail.unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    };

    use zonk_board::{Board, MemoryBoard};
    use zonk_modules::Modules;
    use zonk_runner::{NotSafeLogged, Recorder, record};

    use super::*;

    fn page(name: &str) -> PageId {
        name.parse().unwrap()
    }

    /// An app with no projects, and what keeps it going until the test ends.
    fn app() -> (App, Recorder, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let board = MemoryBoard::new();
        let sockets = board.sockets();
        let modules = Modules::read(&[], &sockets);
        let runner = Runner::new(Ok(Arc::new(board)), modules, &sockets, || {});
        let recorder = record(
            runner.listen(),
            Arc::clone(&store),
            NotSafeLogged::default(),
        );
        let recorder = recorder.unwrap();
        let setup = Setup {
            store,
            runner,
            problems: Vec::new(),
        };
        (App::new(setup), recorder, folder)
    }

    fn elsewhere<T>() -> Result<T, ZonkError> {
        Err(AppError::OpenElsewhere.into())
    }

    #[test]
    fn a_project_made_with_no_blocks_is_empty_and_is_listed() {
        let (app, _recorder, _folder) = app();
        let empty = app.create("Empty", None).unwrap();
        assert_eq!(empty.workspace.get(), "{}");
        let full = app.create("Full", Some(r#"{"blocks":{}}"#)).unwrap();
        assert_eq!(full.workspace.get(), r#"{"blocks":{}}"#);
        let mut names: Vec<String> = app.projects().into_iter().map(|one| one.name).collect();
        names.sort();
        assert_eq!(names, ["Empty", "Full"]);
    }

    #[test]
    fn a_checkpoint_asked_for_without_a_name_is_called_saved_by_you() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        // The same blocks are kept once, so the blocks change before each checkpoint.
        let first = app.checkpoint(&id, None).unwrap();
        let blocks = |text: &str| RawValue::from_string(text.into()).unwrap();
        let saved = app
            .save(&id, &page("mine"), 1, &blocks(r#"{"a":1}"#))
            .unwrap();
        let second = app.checkpoint(&id, Some("  ")).unwrap();
        app.save(&id, &page("mine"), saved, &blocks(r#"{"a":2}"#))
            .unwrap();
        let third = app.checkpoint(&id, Some("Before the loop")).unwrap();
        assert!(first < second && second < third);
        let mut made = app.checkpoints(&id).unwrap();
        made.sort_by_key(|checkpoint| checkpoint.number);
        let names: Vec<Option<&str>> = made.iter().map(|one| one.name.as_deref()).collect();
        let saved = Some("Saved by you");
        assert_eq!(names, [saved, saved, Some("Before the loop")]);
        assert!(made.iter().all(|one| one.kind == Kind::Asked));
    }

    #[test]
    fn only_the_page_that_edits_a_project_renames_it_or_takes_it_back() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        let (_, editor) = app.open(&id, &page("mine"), false).unwrap();
        assert_eq!(editor, Editor::You);
        let number = app.checkpoint(&id, None).unwrap();

        assert_eq!(app.rename(&id, &page("other"), "Taken"), elsewhere());
        assert_eq!(app.go_back(&id, &page("other"), number), elsewhere());
        assert_eq!(app.projects()[0].name, "Lights");

        assert_eq!(app.rename(&id, &page("mine"), "Lamps"), Ok(()));
        assert_eq!(app.projects()[0].name, "Lamps");
        assert_eq!(app.go_back(&id, &page("mine"), number), Ok(()));
        // A page that nobody holds the project against may change it too.
        app.close(&id, &page("mine"));
        assert_eq!(app.rename(&id, &page("other"), "Theirs"), Ok(()));
    }

    fn starts_with_pi(app: &App, id: &ProjectId) -> bool {
        app.store().summary(id).unwrap().start_with_pi
    }

    #[test]
    fn a_page_that_is_only_looking_cant_flip_the_switch() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        app.open(&id, &page("mine"), false).unwrap();
        assert_eq!(
            app.set_start_with_pi(&id, &page("other"), true),
            elsewhere()
        );
        assert!(!starts_with_pi(&app, &id));
        app.set_start_with_pi(&id, &page("mine"), true).unwrap();
        assert_eq!(
            app.set_start_with_pi(&id, &page("other"), false),
            elsewhere()
        );
        assert!(starts_with_pi(&app, &id));
    }

    #[test]
    fn the_page_that_edits_or_any_page_when_nobody_does_flips_the_switch() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        app.set_start_with_pi(&id, &page("anyone"), true).unwrap();
        assert!(starts_with_pi(&app, &id));
        app.open(&id, &page("mine"), false).unwrap();
        app.set_start_with_pi(&id, &page("mine"), false).unwrap();
        assert!(!starts_with_pi(&app, &id));
        app.set_start_with_pi(&id, &page("mine"), true).unwrap();
        assert!(starts_with_pi(&app, &id));
        // Once the page that edits closes it, or goes quiet, another page may.
        app.close(&id, &page("mine"));
        app.set_start_with_pi(&id, &page("other"), false).unwrap();
        assert!(!starts_with_pi(&app, &id));
        app.open(&id, &page("mine"), false).unwrap();
        app.lose_page(&id);
        app.set_start_with_pi(&id, &page("other"), true).unwrap();
        assert!(starts_with_pi(&app, &id));
    }

    #[test]
    fn a_page_that_is_only_looking_can_still_run_the_project_and_make_a_checkpoint() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        app.open(&id, &page("mine"), false).unwrap();
        let other = Caller::Page(page("other"));
        let watching = Watching::default();
        app.run(&id, StartedBy::Zonk, &other, &watching).unwrap();
        assert_eq!(running_names(&app), ["Lights"]);
        let number = app.checkpoint(&id, Some("Looked at")).unwrap();
        let made = app.checkpoints(&id).unwrap();
        assert!(made.iter().any(|one| one.number == number));
        // The page that edits still does.
        let (_, editor) = app.open(&id, &page("mine"), false).unwrap();
        assert_eq!(editor, Editor::You);
    }

    /// A project that turns a light on and keeps it on.
    const KEEPS_A_LIGHT_ON: &str = r#"{"blocks":{"blocks":[{"type":"zonk_when_started","id":"top",
        "next":{"block":{"type":"mod:led_button:set_light","id":"light",
        "fields":{"SOCKET":"D16","STATE":"on"}}}}]}}"#;

    fn running_names(app: &App) -> Vec<String> {
        let seen = app.seen(&page("mine"), None);
        seen.running.into_iter().map(|run| run.name).collect()
    }

    #[test]
    fn a_running_project_goes_on_under_its_new_name() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        let watching = Watching::default();
        app.run(&id, StartedBy::Zonk, &Caller::Unnamed, &watching)
            .unwrap();
        assert_eq!(running_names(&app), ["Lights"]);
        app.rename(&id, &page("mine"), "  Porch light ").unwrap();
        assert_eq!(running_names(&app), ["Porch light"]);
    }

    #[test]
    fn a_rename_that_fails_leaves_the_running_name_alone() {
        let (app, _recorder, _folder) = app();
        app.create("Taken", None).unwrap();
        let id = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        let watching = Watching::default();
        app.run(&id, StartedBy::Zonk, &Caller::Unnamed, &watching)
            .unwrap();
        assert!(app.rename(&id, &page("mine"), "Taken").is_err());
        assert_eq!(running_names(&app), ["Lights"]);
    }

    #[test]
    fn a_project_as_a_file_has_its_name_and_its_blocks_as_last_saved() {
        let (app, _recorder, _folder) = app();
        let made = app.create("Say \"hi\"", Some(r#"{"blocks": {"blocks": []}}"#));
        let id = made.unwrap().id;
        let (name, text) = app.as_file(&id).unwrap();
        assert_eq!(name, "Say \"hi\"");
        assert_eq!(
            text,
            "{\"name\":\"Say \\\"hi\\\"\",\"workspace\":{\"blocks\": {\"blocks\": []}}}\n"
        );
        // Whoever is changing it, and nothing of it changes.
        app.open(&id, &page("mine"), false).unwrap();
        assert_eq!(app.as_file(&id).unwrap().1, text);
        assert_eq!(app.projects()[0].revision, 1);
        let missing = "00000000000000000000000000000000".parse().unwrap();
        assert_eq!(
            app.as_file(&missing),
            Err(zonk_store::StoreError::ProjectMissing.into())
        );
    }

    #[test]
    fn a_deleted_project_is_in_the_trash_until_it_is_taken_back_out() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        assert_eq!(app.deleted().unwrap(), []);
        app.delete(&id, &page("mine")).unwrap();
        assert_eq!(app.projects(), []);
        assert_eq!(app.deleted().unwrap()[0].id, id);
        assert_eq!(app.restore(&id).unwrap().name, "Lights");
        assert_eq!(app.deleted().unwrap(), []);
    }

    #[test]
    fn deleted_projects_are_removed_for_good_one_or_all() {
        let (app, _recorder, _folder) = app();
        let ids = ["Lights", "Bell", "Fan"].map(|name| app.create(name, None).unwrap().id);
        for id in &ids {
            app.delete(id, &page("mine")).unwrap();
        }
        app.remove_deleted(&ids[0]).unwrap();
        assert_eq!(app.deleted().unwrap().len(), 2);
        assert!(app.restore(&ids[0]).is_err());
        assert!(app.remove_deleted(&ids[0]).is_err());
        app.empty_trash().unwrap();
        assert_eq!(app.deleted().unwrap(), []);
        assert_eq!(app.empty_trash(), Ok(()));
    }

    /// Long enough for anything that isn't waiting to have happened.
    const A_WHILE: Duration = Duration::from_millis(300);
    /// Far longer than a start takes on a busy machine.
    const TOO_LONG: Duration = Duration::from_secs(10);

    /// Holds up the first start or delete that gets to `at`. The receiver hears when it does,
    /// and a message on the sender lets it go on, as does dropping the sender when a test fails.
    fn hold_up_at(app: &App, at: Between) -> (Receiver<()>, Sender<()>) {
        let (reached, heard) = mpsc::channel();
        let (go, told) = mpsc::channel::<()>();
        let first = Mutex::new(Some((reached, told)));
        let hold_up: HoldUp = Arc::new(move |here| {
            if here != at {
                return;
            }
            let Some((reached, told)) = lock(&first).take() else {
                return;
            };
            reached.send(()).unwrap();
            told.recv().unwrap_or_default();
        });
        *lock(&app.hold_up) = Some(hold_up);
        (heard, go)
    }

    fn still_waiting<T>(done: &Receiver<T>) -> bool {
        matches!(done.recv_timeout(A_WHILE), Err(RecvTimeoutError::Timeout))
    }

    fn runs_of(app: &App, id: &ProjectId) -> usize {
        let running = app.runner().running().into_iter();
        running.filter(|run| run.project == id.as_str()).count()
    }

    fn run_it(app: &App, id: &ProjectId) -> Result<(RunId, Warning), Refused> {
        app.run(id, StartedBy::Zonk, &Caller::Unnamed, &Watching::default())
    }

    #[test]
    fn a_run_waits_for_a_delete_of_its_project_and_then_finds_it_missing() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        let (app, id) = (&app, &id);
        let (reached, go) = hold_up_at(app, Between::StopAndTrash);
        std::thread::scope(|scope| {
            let deleting = scope.spawn(move || app.delete(id, &page("mine")));
            reached.recv_timeout(TOO_LONG).unwrap();
            let (done, ran) = mpsc::channel();
            scope.spawn(move || done.send(run_it(app, id)).unwrap());
            assert!(still_waiting(&ran), "the run didn't wait for the delete");
            go.send(()).unwrap();
            assert_eq!(deleting.join().unwrap(), Ok(()));
            let refused = ran.recv_timeout(TOO_LONG).unwrap().err().unwrap();
            assert_eq!(
                refused.problem.error,
                zonk_store::StoreError::ProjectMissing.into()
            );
        });
        assert_eq!(runs_of(app, id), 0);
        assert_eq!(app.deleted().unwrap()[0].id, *id);
    }

    #[test]
    fn a_delete_waits_for_a_run_of_its_project_and_then_stops_it() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        let (app, id) = (&app, &id);
        let (reached, go) = hold_up_at(app, Between::ReadAndStart);
        std::thread::scope(|scope| {
            let running = scope.spawn(move || run_it(app, id).is_ok());
            reached.recv_timeout(TOO_LONG).unwrap();
            let (done, deleted) = mpsc::channel();
            scope.spawn(move || done.send(app.delete(id, &page("mine"))).unwrap());
            assert!(
                still_waiting(&deleted),
                "the delete didn't wait for the run"
            );
            go.send(()).unwrap();
            assert!(running.join().unwrap(), "the run didn't start");
            assert_eq!(deleted.recv_timeout(TOO_LONG).unwrap(), Ok(()));
        });
        assert_eq!(runs_of(app, id), 0);
        assert_eq!(app.deleted().unwrap()[0].id, *id);
    }

    #[test]
    fn deleting_one_project_does_not_hold_up_a_run_of_another() {
        let (app, _recorder, _folder) = app();
        let bell = app.create("Bell", None).unwrap().id;
        let lights = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        let (app, bell, lights) = (&app, &bell, &lights);
        let (reached, go) = hold_up_at(app, Between::StopAndTrash);
        std::thread::scope(|scope| {
            let deleting = scope.spawn(move || app.delete(bell, &page("mine")));
            reached.recv_timeout(TOO_LONG).unwrap();
            let (done, ran) = mpsc::channel();
            scope.spawn(move || done.send(run_it(app, lights).is_ok()).unwrap());
            // While the delete is still held up.
            assert_eq!(ran.recv_timeout(TOO_LONG), Ok(true));
            go.send(()).unwrap();
            assert_eq!(deleting.join().unwrap(), Ok(()));
        });
        assert_eq!(runs_of(app, lights), 1);
    }

    #[test]
    fn after_many_deletes_and_runs_from_two_threads_nothing_runs_and_the_project_is_trashed() {
        const ROUNDS: usize = 10;
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        let (app, id) = (&app, &id);
        let deleted = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut started = 0_usize;
                while !deleted.load(Ordering::Relaxed) {
                    started += usize::from(run_it(app, id).is_ok());
                }
                started
            });
            for _ in 0..ROUNDS {
                app.delete(id, &page("mine")).unwrap();
                app.restore(id).unwrap();
            }
            app.delete(id, &page("mine")).unwrap();
            // The runs go on until after the last delete.
            std::thread::sleep(A_WHILE);
            deleted.store(true, Ordering::Relaxed);
        });
        assert_eq!(runs_of(app, id), 0);
        assert_eq!(app.projects(), []);
        assert_eq!(app.deleted().unwrap()[0].id, *id);
    }

    fn entry(seconds: f64, text: &str, detail: Option<&str>) -> Entry {
        Entry {
            seconds,
            when: Stamp::now(),
            kind: EntryKind::Problem,
            text: text.into(),
            detail: detail.map(String::from),
            block: None,
        }
    }

    #[test]
    fn a_log_kept_as_text_has_a_line_for_each_entry_with_its_detail() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        assert_eq!(app.log_text(&id).unwrap(), "");
        let entries = [
            entry(0.0, "Started.", None),
            entry(12.345, "I can't divide by zero.", Some("divide_by_zero")),
        ];
        for line in entries {
            app.store().write_line(&id, line).unwrap();
        }
        assert_eq!(app.log(&id).unwrap().len(), 2);
        assert_eq!(
            app.log_text(&id).unwrap(),
            "      0.00 s  Started.\n     12.35 s  I can't divide by zero.  [divide_by_zero]\n"
        );
    }

    #[test]
    fn a_long_log_gives_only_its_newest_lines() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        for number in 0..MOST_LOG_LINES + 5 {
            app.store()
                .hold(&id, entry(0.0, &format!("line {number}"), None));
        }
        assert_eq!(app.store().save_held(), []);
        let lines = app.log(&id).unwrap();
        assert_eq!(lines.len(), MOST_LOG_LINES);
        assert_eq!(lines[0].text, "line 5");
        assert_eq!(app.log_text(&id).unwrap().lines().count(), MOST_LOG_LINES);
    }

    #[test]
    fn why_a_project_did_not_start_is_in_its_log_and_its_pages_hear_of_it() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", None).unwrap().id;
        app.store().set_start_with_pi(&id, true).unwrap();
        let mut lines = app.store().log_changes(&id);
        // It was never run with ZONK!, so there is nothing to start.
        app.start_projects();
        assert!(lines.has_changed().unwrap(), "the page hears of the line");
        lines.mark_unchanged();
        assert_eq!(app.store().lines_added(&id), 1);
        app.skip_projects();
        assert!(lines.has_changed().unwrap());
        assert_eq!(app.store().lines_added(&id), 2);
        let texts: Vec<String> = app.log(&id).unwrap().into_iter().map(|l| l.text).collect();
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert!(
            texts[0].starts_with("I couldn't start Lights."),
            "{texts:?}"
        );
        assert!(texts[1].contains("Lights"), "{texts:?}");
        assert_eq!(app.problems().len(), 2);
    }

    #[test]
    fn a_warning_says_whether_it_is_about_sharing_a_socket() {
        assert_eq!(Warning::from(None), Warning::default());
        assert_eq!(Warning::default().words, None);
        let clash = AppError::StartClash {
            project: "Lights".into(),
            module: "buzzer".into(),
            socket: "D5".into(),
        };
        let blocked = AppError::StartBlocked {
            project: "Lights".into(),
            module: "buzzer".into(),
            socket: "D5".into(),
        };
        for error in [clash, blocked] {
            let error = ZonkError::from(error);
            let warning = Warning::from(Some(error.clone()));
            assert!(warning.clash, "{warning:?}");
            assert_eq!(warning.words, Some(error.message()));
        }
        let other = ZonkError::from(AppError::OpenElsewhere);
        let warning = Warning::from(Some(other.clone()));
        assert!(!warning.clash);
        assert_eq!(warning.words, Some(other.message()));
    }

    /// A long note on a buzzer, so the tune is still playing while a test looks.
    fn try_a_tune(app: &App, on: &str, socket: &str) -> Result<RunId, Refused> {
        app.try_tune(&page(on), "mod:buzzer:play_tune", socket, "A4:8", 60.0)
    }

    /// The runs every page is told of, as the page gets them.
    fn running_as_sent(app: &App) -> String {
        serde_json::to_string(&app.seen(&page("other"), None).running).unwrap()
    }

    /// Waits until a run is no longer listed.
    fn wait_until_gone(app: &App, run: RunId) {
        let until = Instant::now() + TOO_LONG;
        while app.runner().running().iter().any(|one| one.run == run) {
            assert!(Instant::now() < until, "{run} didn't end");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn pages_are_told_of_a_project_and_a_tune_as_they_always_were() {
        let (app, _recorder, _folder) = app();
        let id = app.create("Lights", Some(KEEPS_A_LIGHT_ON)).unwrap().id;
        let (project, _) = run_it(&app, &id).unwrap();
        let until = Instant::now() + TOO_LONG;
        while !running_as_sent(&app).contains("keeping_on") {
            assert!(Instant::now() < until, "{}", running_as_sent(&app));
            std::thread::sleep(Duration::from_millis(10));
        }
        let tune = try_a_tune(&app, "mine", "D5").unwrap();
        assert_eq!(
            running_as_sent(&app),
            format!(
                "[{{\"run\":{project},\"project\":\"{id}\",\"name\":\"Lights\",\
                 \"phase\":\"keeping_on\",\"uses\":[{{\"socket\":\"D16\",\"module\":\"LED button\"}}]}},\
                 {{\"run\":{tune},\"project\":\"tune:mine\",\"name\":\"A tune\",\
                 \"phase\":\"running\",\"uses\":[{{\"socket\":\"D5\",\"module\":\"buzzer\"}}]}}]"
            )
        );
    }

    #[test]
    fn a_tune_keeps_its_buzzer_from_a_project_with_the_usual_words() {
        let (app, _recorder, _folder) = app();
        let tune = try_a_tune(&app, "mine", "D5").unwrap();
        let wants_the_buzzer = r#"{"blocks":{"blocks":[{"type":"zonk_when_started","id":"top",
            "next":{"block":{"type":"mod:buzzer:start_tone","id":"tone",
            "fields":{"SOCKET":"D5"},"inputs":{"HZ":{"block":{"type":"zonk_number","id":"n",
            "fields":{"NUM":440}}}}}}}]}}"#;
        let id = app.create("Bell", Some(wants_the_buzzer)).unwrap().id;
        let refused = run_it(&app, &id).unwrap_err();
        assert_eq!(refused.holder, Some(tune));
        let leased = RunError::SocketLeased {
            project: "A tune".into(),
            module: "buzzer".into(),
            socket: "D5".into(),
        };
        assert_eq!(refused.problem.error, leased.into());
        // Once the tune is stopped, the project gets the buzzer.
        app.stop_tune(&page("mine")).unwrap();
        run_it(&app, &id).unwrap();
    }

    #[test]
    fn stopping_one_page_s_tune_leaves_another_page_s_tune_playing() {
        let (app, _recorder, _folder) = app();
        let first = try_a_tune(&app, "first", "D5").unwrap();
        let second = try_a_tune(&app, "second", "D16").unwrap();
        app.stop_tune(&page("first")).unwrap();
        wait_until_gone(&app, first);
        let runs: Vec<RunId> = app.runner().running().iter().map(|one| one.run).collect();
        assert_eq!(runs, [second]);
        // A page that tries no tune stops nothing.
        app.stop_tune(&page("third")).unwrap();
        let runs: Vec<RunId> = app.runner().running().iter().map(|one| one.run).collect();
        assert_eq!(runs, [second]);
        app.stop_tune(&page("second")).unwrap();
        wait_until_gone(&app, second);
    }
}
