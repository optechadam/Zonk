//! Everything the web server works with.

use std::{
    collections::{BTreeMap, BTreeSet},
    net::IpAddr,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::value::RawValue;
use zonk_board::Sockets;
use zonk_errors::ZonkError;
use zonk_runner::{Broke, Edited, Refused, Request, RunError, Runner, StartedBy, StoppedBy};
use zonk_store::{Entry, EntryKind, Kind, Project, ProjectId, Stamp, Store, Summary};
use zonk_util::sync::{Changes, Watch, lock};
use zonk_wire::{Lease, Live, RunId, Running};

use crate::{
    WebError,
    answer::Failure,
    blocks::editor_blocks,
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
    pub(crate) name: String,
    pub(crate) class_code: ClassCode,
    pub(crate) on_network: bool,
    pub(crate) store: Arc<Store>,
    pub(crate) runner: Runner,
    /// The answer to `/api/blocks`, which never changes while Zonk runs.
    pub(crate) blocks: String,
    /// The answer to `/api/lessons`, with block samples in this Pi's blocks.
    pub(crate) lessons: String,
    /// Teachers' pathways, with block samples in this Pi's blocks.
    pub(crate) pathways: Served,
    problems: Mutex<Vec<ZonkError>>,
    pages: Mutex<Pages>,
    /// Counts changes to what pages see of `pages`.
    changes: Changes,
    /// How many times pages have looked, for tests.
    #[cfg(any(test, feature = "test-fixtures"))]
    pub(crate) looks: std::sync::atomic::AtomicU64,
}

#[derive(Default)]
struct Pages {
    /// The page that may change each project, and when it was last heard from.
    editing: BTreeMap<ProjectId, (String, Instant)>,
    /// The revision each project had when it was last run.
    ran: BTreeMap<ProjectId, u64>,
}

/// Who may change a project, as one page sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Editor {
    You,
    SomeoneElse,
    Nobody,
}

/// What pages see, up to 10 times a second.
#[derive(Debug, Serialize)]
pub(crate) struct Seen {
    running: Vec<Running>,
    /// The project that the page said it has open. With no `project`, it has been deleted.
    asked: Option<String>,
    project: Option<SeenProject>,
}

#[derive(Debug, Serialize)]
struct SeenProject {
    id: ProjectId,
    revision: u64,
    name: String,
    start_with_pi: bool,
    editor: Editor,
    ran_revision: Option<u64>,
    live: Option<Live>,
    /// How many lines its log has had, so a page showing the log knows to look again.
    log_lines: u64,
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
        })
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
    pub(crate) fn set_start_with_pi(
        &self,
        id: &ProjectId,
        on: bool,
    ) -> Result<Option<ZonkError>, ZonkError> {
        self.store.set_start_with_pi(id, on)?;
        Ok(if on { self.start_warning(id) } else { None })
    }

    /// The projects that start with the Pi, in order, and what would keep each from starting. A
    /// project that starts gets its sockets, and later ones can't have them.
    pub(crate) fn starts(&self) -> Vec<Start> {
        let mut taken: Vec<(Lease, &Summary)> = Vec::new();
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
                    let mut clashes = taken
                        .iter()
                        .filter(|(lease, _)| wanted.iter().any(|want| want.socket == lease.socket));
                    if let Some((lease, first)) = clashes.next() {
                        let clash = ZonkError::from(WebError::StartClash {
                            project: first.name.clone(),
                            module: lease.module.clone(),
                            socket: lease.socket.clone(),
                        });
                        (Some(clash), Some(first.id.clone()))
                    } else {
                        taken.extend(wanted.into_iter().map(|lease| (lease, project)));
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
        page: &str,
        take_over: bool,
    ) -> Result<(Project, Editor), ZonkError> {
        let mut editor = self.editor(id, page);
        if take_over && editor == Editor::SomeoneElse {
            self.store.checkpoint(id, Kind::Before, None)?;
            editor = Editor::Nobody;
        }
        let project = self.store.get(id)?;
        if editor == Editor::Nobody {
            let holder = (page.to_owned(), Instant::now());
            self.pages().editing.insert(id.clone(), holder);
            self.changes.changed();
            editor = Editor::You;
        }
        Ok((project, editor))
    }

    /// Lets others change the project that this page had open.
    pub(crate) fn close(&self, id: &ProjectId, page: &str) {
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

    fn editor(&self, id: &ProjectId, page: &str) -> Editor {
        match self.pages().editing.get(id) {
            Some((holder, _)) if holder == page => Editor::You,
            Some((_, heard)) if heard.elapsed() < PAGE_GONE => Editor::SomeoneElse,
            // Nobody has it open, or the page that had it has gone quiet.
            Some(_) | None => Editor::Nobody,
        }
    }

    /// Notes that a page is still there.
    pub(crate) fn heard_from(&self, id: &ProjectId, page: &str) {
        if let Some((holder, heard)) = self.pages().editing.get_mut(id)
            && holder == page
        {
            *heard = Instant::now();
        }
    }

    /// Checks that a page may change a project. A page that lost its connection for a while may
    /// go on, unless someone else started in the meantime.
    pub(crate) fn check_editor(&self, id: &ProjectId, page: &str) -> Result<(), ZonkError> {
        match self.editor(id, page) {
            Editor::SomeoneElse => Err(WebError::OpenElsewhere.into()),
            Editor::You | Editor::Nobody => Ok(()),
        }
    }

    /// Saves a page's blocks. If the page may not change the project, they become a checkpoint.
    pub(crate) fn save(
        &self,
        id: &ProjectId,
        page: &str,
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
        if self.runner.stop_if_changed(id.as_str(), workspace.get()) == Edited::Same {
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
        watching: &Watching,
    ) -> Result<(RunId, Option<ZonkError>), Failure> {
        let project = self.store.get(id)?;
        let workspace = project.workspace.get();
        let run = self.start(id.as_str(), &project.name, workspace, by, watching)?;
        self.pages().ran.insert(id.clone(), project.revision);
        self.changes.changed();
        if by == StartedBy::Step {
            // Someone looking for a mistake doesn't want the Pi to start with this version.
            return Ok((run, None));
        }
        // Its blocks run whether or not the copy can be kept, for example in a newer Zonk's file.
        if let Err(error) = self.store.mark_run(&project) {
            tracing::warn!(%error, %id, "the version that ran wasn't kept");
        }
        let warning = project
            .start_with_pi
            .then(|| self.start_warning(id))
            .flatten();
        Ok((run, warning))
    }

    /// Plays some notes on a buzzer, for the tune grid.
    pub(crate) fn try_tune(
        &self,
        page: &str,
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
        Ok(self.start(&project, "A tune", &workspace, StartedBy::Zonk, &none)?)
    }

    /// Stops the tune that this page is trying out.
    pub(crate) fn stop_tune(&self, page: &str) -> Result<(), ZonkError> {
        let project = format!("{TUNE_PROJECT}{page}");
        self.runner.stop_project(&project, StoppedBy::Stop)
    }

    fn start(
        &self,
        project: &str,
        name: &str,
        workspace: &str,
        by: StartedBy,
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
            seed: u64::from_be_bytes(seed),
            breakpoints: &watching.breakpoints,
            slow: watching.slow,
        })
    }

    /// Stops a project if it is running, then moves it to the trash.
    pub(crate) fn delete(&self, id: &ProjectId, page: &str) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        self.runner.stop_project(id.as_str(), StoppedBy::Deleted)?;
        self.store.delete(id)
    }

    /// What one page should see now.
    pub(crate) fn seen(&self, page: &str, project: Option<&str>) -> Seen {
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
                id: summary.id,
            })
        });
        Seen {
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

    /// Ways to wait until what a page sees may have changed: the runs, the projects, and who
    /// has each one open.
    pub(crate) fn changes(&self) -> [Watch; 3] {
        [
            self.runner.changes(),
            self.store.changes(),
            self.changes.watch(),
        ]
    }

    fn pages(&self) -> MutexGuard<'_, Pages> {
        lock(&self.pages)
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
