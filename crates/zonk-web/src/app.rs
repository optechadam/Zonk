//! Everything the web server works with.

use std::{
    collections::{BTreeMap, BTreeSet},
    net::IpAddr,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use axum::body::Bytes;
use serde_json::value::RawValue;
use zonk_blocks::editor_blocks;
use zonk_board::Sockets;
use zonk_errors::ZonkError;
use zonk_runner::{
    Broke, Caller, Edited, Refused, Request, RunError, Runner, StartedBy, StoppedBy, clash,
};
use zonk_store::{Checkpoint, Entry, EntryKind, Kind, Project, ProjectId, Stamp, Store, Summary};
use zonk_util::sync::{Changes, Watch, lock};
use zonk_wire::{
    Lease, RunId,
    api::{Editor, PageId},
    messages::{LIVE_VERSION, Seen, SeenProject},
};

use crate::{
    WebError,
    answer::Failure,
    class_code::{Access, ClassCode, read_secret},
    lessons::lessons_json,
    pathways::{PathwayFiles, Served},
};

/// How the page that starts a run wants it: where it pauses, and how slowly it goes. A project
/// that starts with the Pi has neither.
#[derive(Debug, Default)]
pub(crate) struct Watching {
    pub(crate) breakpoints: BTreeSet<String>,
    pub(crate) slow: Option<Duration>,
}

/// A page pings every 3 seconds. One that hasn't been heard from for this long is gone: its
/// connection closes, and it no longer holds its project.
pub(crate) const PAGE_GONE: Duration = Duration::from_secs(10);
/// A tune that someone tries out runs as a project with a name like this.
const TUNE_PROJECT: &str = "tune:";
/// The most lines of a project's log that a page or a saved file gets, the newest ones.
const MOST_LOG_LINES: usize = 1_000;
/// The name of a checkpoint that someone asked for without naming it.
const SAVED_BY_YOU: &str = "Saved by you";

/// What may keep projects from starting with the Pi, in words for a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Warning {
    pub(crate) words: Option<String>,
    /// Whether it is about two projects wanting the same socket.
    pub(crate) clash: bool,
}

impl From<Option<ZonkError>> for Warning {
    fn from(warning: Option<ZonkError>) -> Self {
        let clash = matches!(
            warning.as_ref().and_then(ZonkError::downcast_ref),
            Some(WebError::StartClash { .. } | WebError::StartBlocked { .. })
        );
        Self {
            words: warning.map(|warning| warning.message()),
            clash,
        }
    }
}

/// Something a page asks a run to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunAction {
    Stop,
    Pause,
    Step,
    StepOver,
    StepOut,
    KeepGoing,
}

/// A project that starts with the Pi.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Start {
    pub(crate) id: ProjectId,
    pub(crate) name: String,
    /// What would keep it from starting.
    pub(crate) problem: Option<ZonkError>,
    /// The earlier project that would have one of its sockets.
    pub(crate) blocked_by: Option<ProjectId>,
}

/// What the web server needs to start.
pub struct Setup {
    /// This Pi's name on the network.
    pub name: String,
    /// Who may use the editor.
    pub access: Access,
    /// Whether other computers can reach it, for the status page.
    pub on_network: bool,
    /// The sockets on the board.
    pub sockets: Sockets,
    /// Where projects are kept.
    pub store: Arc<Store>,
    /// What runs them.
    pub runner: Runner,
    /// Problems found while starting, for the status page.
    pub problems: Vec<ZonkError>,
    /// Teachers' pathways, as their files.
    pub pathways: Vec<PathwayFiles>,
}

/// The web server's parts, shared by every request.
pub struct App {
    name: String,
    class_code: ClassCode,
    on_network: bool,
    store: Arc<Store>,
    runner: Runner,
    /// The answer to `/api/blocks`, which never changes while Zonk runs.
    blocks: String,
    /// The answer to `/api/lessons`, with block samples in this Pi's blocks.
    lessons: String,
    /// Teachers' pathways, with block samples in this Pi's blocks.
    pathways: Served,
    problems: Mutex<Vec<ZonkError>>,
    pages: Mutex<Pages>,
    /// Counts changes to what pages see of `pages`.
    changes: Changes,
    /// How many times pages have looked, for tests.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) looks: std::sync::atomic::AtomicU64,
    /// The version of the live messages that pages are told, for tests of a page that is older
    /// than its Pi.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) live_version: std::sync::atomic::AtomicU32,
}

#[derive(Default)]
struct Pages {
    /// The page that may change each project, and when it was last heard from.
    editing: BTreeMap<ProjectId, (PageId, Instant)>,
    /// The revision each project had when it was last run.
    ran: BTreeMap<ProjectId, u64>,
}

impl App {
    /// Puts the parts together. The folder is for this Pi's own secret.
    pub fn new(setup: Setup, folder: &Path) -> Result<Self, ZonkError> {
        let modules = setup.runner.modules();
        let mut problems = setup.problems;
        problems.extend(setup.runner.board_problem().cloned());
        problems.extend(modules.problems().iter().cloned().map(ZonkError::from));
        problems.extend(setup.store.problems());
        let blocks = editor_blocks(modules, &setup.sockets);
        let (pathways, troubles) = Served::read(setup.pathways, &blocks, modules);
        problems.extend(troubles.into_iter().map(ZonkError::from));
        Ok(Self {
            name: setup.name,
            class_code: ClassCode::new(setup.access, read_secret(folder)?),
            on_network: setup.on_network,
            lessons: lessons_json(&blocks),
            pathways,
            blocks: blocks.to_string(),
            store: setup.store,
            runner: setup.runner,
            problems: Mutex::new(problems),
            pages: Mutex::default(),
            changes: Changes::new(),
            #[cfg(any(test, feature = "test-fixtures"))]
            looks: std::sync::atomic::AtomicU64::new(0),
            #[cfg(any(test, feature = "test-fixtures"))]
            live_version: std::sync::atomic::AtomicU32::new(LIVE_VERSION),
        })
    }

    /// This Pi's name on the network.
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    /// Whether other computers can reach the editor.
    pub(crate) fn on_network(&self) -> bool {
        self.on_network
    }

    /// Whether nobody may use the editor, because its settings couldn't be read.
    pub(crate) fn is_locked(&self) -> bool {
        *self.class_code.access() == Access::Locked
    }

    /// Whether the editor asks for a class code.
    pub(crate) fn asks_for_code(&self) -> bool {
        matches!(self.class_code.access(), Access::Code(_))
    }

    /// Checks a class code typed at this address. Returns the cookie that lets its browser in.
    pub(crate) fn log_in(&self, from: IpAddr, code: &str) -> Result<String, WebError> {
        self.class_code.log_in(from, code)
    }

    /// Whether a request with these cookies may use the editor.
    pub(crate) fn allows(&self, cookies: &str) -> bool {
        self.class_code.allows(cookies)
    }

    /// The blocks the editor offers, as JSON.
    pub(crate) fn blocks(&self) -> &str {
        &self.blocks
    }

    /// The lessons, as JSON.
    pub(crate) fn lessons(&self) -> &str {
        &self.lessons
    }

    /// The list of pathways, as JSON.
    pub(crate) fn pathways(&self) -> &str {
        &self.pathways.list
    }

    /// One pathway, as JSON.
    pub(crate) fn pathway(&self, id: &str) -> Result<&str, WebError> {
        let found = self.pathways.get(id);
        found.ok_or_else(|| WebError::NoPathway { id: id.to_owned() })
    }

    /// One of a pathway's pictures: what kind of file it is, and the file.
    pub(crate) fn picture(&self, id: &str, path: &str) -> Result<(&'static str, Bytes), WebError> {
        let found = self.pathways.picture(id, path);
        found.ok_or_else(|| WebError::NoPicture {
            pathway: id.to_owned(),
            picture: path.to_owned(),
        })
    }

    /// Every project, as My projects lists them.
    pub(crate) fn projects(&self) -> Vec<Summary> {
        self.store.list()
    }

    /// Makes a project, empty unless it is given blocks.
    pub(crate) fn create(&self, name: &str, workspace: Option<&str>) -> Result<Project, ZonkError> {
        self.store.create(name, workspace.unwrap_or("{}"))
    }

    /// Makes a copy of a project as it was last saved. Any page may, whoever is changing the
    /// project, because nothing of the project changes.
    pub(crate) fn duplicate(&self, id: &ProjectId, name: &str) -> Result<Project, ZonkError> {
        self.store.duplicate(id, name)
    }

    /// Gives a project a new name, if this page may change it.
    pub(crate) fn rename(
        &self,
        id: &ProjectId,
        page: &PageId,
        name: &str,
    ) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        self.store.rename(id, name)
    }

    /// A project's checkpoints.
    pub(crate) fn checkpoints(&self, id: &ProjectId) -> Result<Vec<Checkpoint>, ZonkError> {
        self.store.checkpoints(id)
    }

    /// Makes a checkpoint because someone asked for one. It is kept like a named one, so it gets
    /// a name even if they gave none. Returns its number.
    pub(crate) fn checkpoint(&self, id: &ProjectId, name: Option<&str>) -> Result<u64, ZonkError> {
        let name = name.filter(|name| !name.trim().is_empty());
        let name = name.unwrap_or(SAVED_BY_YOU);
        self.store.checkpoint(id, Kind::Asked, Some(name))
    }

    /// Takes a project back to a checkpoint, if this page may change it.
    pub(crate) fn go_back(
        &self,
        id: &ProjectId,
        page: &PageId,
        number: u64,
    ) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        self.store.go_back(id, number).map(|_project| ())
    }

    /// The projects in the trash.
    pub(crate) fn deleted(&self) -> Result<Vec<Summary>, ZonkError> {
        self.store.deleted()
    }

    /// Takes a project back out of the trash.
    pub(crate) fn restore(&self, id: &ProjectId) -> Result<Summary, ZonkError> {
        self.store.undelete(id)
    }

    /// The newest lines of a project's log.
    pub(crate) fn log(&self, id: &ProjectId) -> Result<Vec<Entry>, ZonkError> {
        self.store.newest_lines(id, MOST_LOG_LINES)
    }

    /// The newest lines of a project's log as a text file to keep, with the detail for whoever
    /// is looking for the cause.
    pub(crate) fn log_text(&self, id: &ProjectId) -> Result<String, ZonkError> {
        Ok(self.log(id)?.iter().map(as_text).collect())
    }

    /// Changes where a run pauses.
    pub(crate) fn set_breakpoints(&self, run: RunId, blocks: BTreeSet<String>) {
        self.runner.set_breakpoints(run, blocks);
    }

    /// Changes how slowly a run goes: the wait before each block, or none for full speed.
    pub(crate) fn set_slow(&self, run: RunId, gap: Option<Duration>) {
        self.runner.set_slow(run, gap);
    }

    /// Gives a run the answer typed for the oldest question it asked.
    pub(crate) fn give_answer(&self, run: RunId, text: String) {
        self.runner.answer(run, text);
    }

    /// Asks a run to do something. A run that has ended has nothing to do.
    pub(crate) fn ask(&self, run: RunId, action: RunAction, caller: &Caller) {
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
    pub(crate) fn stop_everything(&self, caller: &Caller) {
        self.runner
            .stop_everything(StoppedBy::StopEverything, caller);
    }

    /// What went wrong while starting, with the detail, because whoever reads it has to fix it.
    pub(crate) fn problems(&self) -> Vec<(String, String)> {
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
                    WebError::NotStarted {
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
        let skipped = ZonkError::from(WebError::StartsSkipped { projects: names });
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
        let written = self.store.log(id).and_then(|log| Ok(log.add(&[entry])?));
        if let Err(error) = written {
            tracing::error!(%error, %id, "a log couldn't be written");
        }
    }

    fn start_last_run(&self, id: &ProjectId) -> Result<(), ZonkError> {
        let ran = self.store.last_run(id)?;
        self.start(
            id.as_str(),
            &ran.name,
            ran.workspace.get(),
            StartedBy::Pi,
            &Caller::Pi,
            &Watching::default(),
        )
        .map_err(|refused| refused.problem.error)?;
        // Pages say so if the blocks have changed since.
        if self.store.get(id)?.workspace.get() == ran.workspace.get() {
            self.pages().ran.insert(id.clone(), ran.revision);
            self.changes.changed();
        }
        Ok(())
    }

    /// Switches "Run when the Pi turns on". Returns what may keep it, or another project that
    /// starts with the Pi, from starting.
    pub(crate) fn set_start_with_pi(&self, id: &ProjectId, on: bool) -> Result<Warning, ZonkError> {
        self.store.set_start_with_pi(id, on)?;
        let warning = if on { self.start_warning(id) } else { None };
        Ok(warning.into())
    }

    /// The projects that start with the Pi, in order, and what would keep each from starting. A
    /// project that starts gets its sockets, and later ones can't have them.
    pub(crate) fn starts(&self) -> Vec<Start> {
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
                        let clash = ZonkError::from(WebError::StartClash {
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
        let Some(WebError::StartClash { module, socket, .. }) = problem.downcast_ref() else {
            return None;
        };
        Some(ZonkError::from(WebError::StartBlocked {
            project: blocked.name,
            module: module.clone(),
            socket: socket.clone(),
        }))
    }

    /// Changes the order that projects start in when the Pi turns on.
    pub(crate) fn set_start_order(&self, ids: &[ProjectId]) -> Result<Vec<Start>, ZonkError> {
        self.store.set_start_order(ids)?;
        Ok(self.starts())
    }

    /// Opens a project in a page. Returns it, and whether the page may change it.
    pub(crate) fn open(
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
    pub(crate) fn close(&self, id: &ProjectId, page: &PageId) {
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
    pub(crate) fn heard_from(&self, id: &ProjectId, page: &PageId) {
        if let Some((holder, heard)) = self.pages().editing.get_mut(id)
            && holder == page
        {
            *heard = Instant::now();
        }
    }

    /// Checks that a page may change a project. A page that lost its connection for a while may
    /// go on, unless someone else started in the meantime.
    pub(crate) fn check_editor(&self, id: &ProjectId, page: &PageId) -> Result<(), ZonkError> {
        match self.editor(id, page) {
            Editor::SomeoneElse => Err(WebError::OpenElsewhere.into()),
            Editor::You | Editor::Nobody => Ok(()),
        }
    }

    /// Saves a page's blocks. If the page may not change the project, they become a checkpoint.
    pub(crate) fn save(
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
        // What runs is always what the blocks say: blocks that do something else stop the run.
        // Blocks that were only moved still do what runs, so pages say it is the newest version.
        let by = Caller::Page(page.clone());
        if self
            .runner
            .stop_if_changed(id.as_str(), workspace.get(), &by)
            == Edited::Same
        {
            self.pages().ran.insert(id.clone(), saved);
            self.changes.changed();
        }
        Ok(saved)
    }

    /// Runs the version that is on disk, as the page watching it asks. Also gives what may keep
    /// it, or another project, from starting with the Pi, if it starts with the Pi.
    pub(crate) fn run(
        &self,
        id: &ProjectId,
        by: StartedBy,
        caller: &Caller,
        watching: &Watching,
    ) -> Result<(RunId, Warning), Failure> {
        let project = self.store.get(id)?;
        let workspace = project.workspace.get();
        let run = self.start(id.as_str(), &project.name, workspace, by, caller, watching)?;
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
    pub(crate) fn try_tune(
        &self,
        page: &PageId,
        block: &str,
        socket: &str,
        notes: &str,
        tempo: f64,
    ) -> Result<RunId, Failure> {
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
        let project = format!("{TUNE_PROJECT}{page}");
        let workspace = workspace.to_string();
        let none = Watching::default();
        let caller = Caller::Page(page.clone());
        let by = StartedBy::Zonk;
        Ok(self.start(&project, "A tune", &workspace, by, &caller, &none)?)
    }

    /// Stops the tune that this page is trying out.
    pub(crate) fn stop_tune(&self, page: &PageId) -> Result<(), ZonkError> {
        let project = format!("{TUNE_PROJECT}{page}");
        let caller = Caller::Page(page.clone());
        self.runner.stop_project(&project, StoppedBy::Stop, &caller)
    }

    fn start(
        &self,
        project: &str,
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
            project,
            name,
            workspace,
            by,
            caller,
            seed: u64::from_be_bytes(seed),
            breakpoints: &watching.breakpoints,
            slow: watching.slow,
        })
    }

    /// Stops a project if it is running, then moves it to the trash.
    pub(crate) fn delete(&self, id: &ProjectId, page: &PageId) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        let caller = Caller::Page(page.clone());
        self.runner
            .stop_project(id.as_str(), StoppedBy::Deleted, &caller)?;
        self.store.delete(id)
    }

    /// What one page should see now.
    pub(crate) fn seen(&self, page: &PageId, project: Option<&str>) -> Seen {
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
                live: self.runner.live(id.as_str()),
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

    /// The version of the live messages, which the first message of a connection carries.
    pub(crate) fn live_version(&self) -> u32 {
        #[cfg(any(test, feature = "test-fixtures"))]
        return self.live_version.load(std::sync::atomic::Ordering::Relaxed);
        #[cfg(not(any(test, feature = "test-fixtures")))]
        LIVE_VERSION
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

    /// Whether a `Host` header names this Pi. Anything else means a page from somewhere else is
    /// trying to reach it under another name.
    pub(crate) fn is_called(&self, host: &str) -> bool {
        let host = host.rsplit_once(':').map_or(host, |(name, port)| {
            let port_only = port.chars().all(|digit| digit.is_ascii_digit());
            if port_only { name } else { host }
        });
        let address = host.trim_start_matches('[').trim_end_matches(']');
        if address.parse::<IpAddr>().is_ok() {
            return true;
        }
        let host = host.trim_end_matches('.').to_lowercase();
        let host = host.strip_suffix(".local").unwrap_or(&host);
        if host == "localhost" {
            return true;
        }
        // If two Pis have the same name, the network calls the second one `name-2`.
        let rest = host.strip_prefix(&self.name.to_lowercase());
        rest.is_some_and(|rest| {
            let number = rest.strip_prefix('-').unwrap_or("x");
            rest.is_empty()
                || (!number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit()))
        })
    }

    /// Ways to wait until what every page sees may have changed: which projects run and their
    /// phases, the projects, and who has each one open. See [`Self::run_changes`] for the rest
    /// of what a run does.
    pub(crate) fn changes(&self) -> [Watch; 3] {
        [
            self.runner.changes(),
            self.store.changes(),
            self.changes.watch(),
        ]
    }

    /// A way to wait until what a page sees of one project's run may have changed. Another
    /// project's run doesn't wake whoever waits here.
    pub(crate) fn run_changes(&self, project: &str) -> Watch {
        self.runner.changes_of(project)
    }

    /// A way to wait until one project's log has had another line, which only its own pages
    /// show. Nothing to wait for if this isn't a project's ID.
    pub(crate) fn log_changes(&self, project: &str) -> Option<Watch> {
        let id: ProjectId = project.parse().ok()?;
        Some(self.store.log_changes(&id))
    }

    fn pages(&self) -> MutexGuard<'_, Pages> {
        lock(&self.pages)
    }

    /// The projects, for tests.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// What runs the projects, for tests.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) fn runner(&self) -> &Runner {
        &self.runner
    }

    /// Pretends that a page went silent a while ago.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) fn lose_page(&self, id: &ProjectId) {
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
    use zonk_board::MemoryBoard;
    use zonk_runner::Recorder;

    use super::*;

    fn page(name: &str) -> PageId {
        name.parse().unwrap()
    }
    use crate::testing::app_on;

    /// An app with no projects, and what keeps it going until the test ends.
    fn app() -> (Arc<App>, Recorder, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let board = MemoryBoard::new();
        let (app, recorder) = app_on(&board, &store, folder.path(), Access::Open, &[]).unwrap();
        (app, recorder, folder)
    }

    fn elsewhere<T>() -> Result<T, ZonkError> {
        Err(WebError::OpenElsewhere.into())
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
        let log = app.store().log(&id).unwrap();
        let entries = [
            entry(0.0, "Started.", None),
            entry(12.345, "I can't divide by zero.", Some("divide_by_zero")),
        ];
        log.add(&entries).unwrap();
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
        let entries: Vec<Entry> = (0..MOST_LOG_LINES + 5)
            .map(|number| entry(0.0, &format!("line {number}"), None))
            .collect();
        app.store().log(&id).unwrap().add(&entries).unwrap();
        let lines = app.log(&id).unwrap();
        assert_eq!(lines.len(), MOST_LOG_LINES);
        assert_eq!(lines[0].text, "line 5");
        assert_eq!(app.log_text(&id).unwrap().lines().count(), MOST_LOG_LINES);
    }

    #[test]
    fn a_warning_says_whether_it_is_about_sharing_a_socket() {
        assert_eq!(Warning::from(None), Warning::default());
        assert_eq!(Warning::default().words, None);
        let clash = WebError::StartClash {
            project: "Lights".into(),
            module: "buzzer".into(),
            socket: "D5".into(),
        };
        let blocked = WebError::StartBlocked {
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
        let other = ZonkError::from(WebError::OpenElsewhere);
        let warning = Warning::from(Some(other.clone()));
        assert!(!warning.clash);
        assert_eq!(warning.words, Some(other.message()));
    }

    #[test]
    fn a_pathway_or_picture_that_is_not_there_is_named_in_the_error() {
        let (app, _recorder, _folder) = app();
        assert!(app.pathways().starts_with('['), "{}", app.pathways());
        assert_eq!(
            app.pathway("nowhere"),
            Err(WebError::NoPathway {
                id: "nowhere".into()
            })
        );
        assert_eq!(
            app.picture("nowhere", "cat.png"),
            Err(WebError::NoPicture {
                pathway: "nowhere".into(),
                picture: "cat.png".into()
            })
        );
    }

    #[test]
    fn an_open_editor_on_this_pi_only_says_so() {
        let (app, _recorder, _folder) = app();
        assert_eq!(app.name(), crate::testing::NAME);
        assert!(!app.on_network());
        assert!(!app.is_locked());
        assert!(!app.asks_for_code());
        assert!(app.allows(""), "an open editor lets everyone in");
        assert!(app.blocks().contains("zonk_when_started"));
        assert!(app.lessons().starts_with('{') || app.lessons().starts_with('['));
    }
}
