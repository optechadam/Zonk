//! Everything the web server works with.

use std::{
    collections::BTreeMap,
    net::IpAddr,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::value::RawValue;
use zonk_errors::ZonkError;
use zonk_runner::{Live, Request, RunId, Runner, Running, StartedBy, StoppedBy};
use zonk_store::{Kind, Project, Store};

use crate::{
    answer::Failure,
    blocks::editor_blocks,
    class_code::{Access, ClassCode, read_secret},
};

/// A page that hasn't been heard from for this long no longer holds its project.
const PAGE_GONE: Duration = Duration::from_secs(10);
/// A tune that someone tries out runs as a project with a name like this.
const TUNE_PROJECT: &str = "tune:";

/// What the web server needs to start.
pub struct Setup {
    /// This Pi's name on the network.
    pub name: String,
    /// Who may use the editor.
    pub access: Access,
    /// Whether other computers can reach it, for the status page.
    pub on_network: bool,
    /// The sockets on the board.
    pub sockets: Vec<String>,
    /// Where projects are kept.
    pub store: Arc<Store>,
    /// What runs them.
    pub runner: Runner,
    /// Problems found while starting, for the status page.
    pub problems: Vec<ZonkError>,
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
    problems: Vec<ZonkError>,
    pages: Mutex<Pages>,
}

#[derive(Default)]
struct Pages {
    /// The page that may change each project, and when it was last heard from.
    editing: BTreeMap<String, (String, Instant)>,
    /// The revision each project had when it was last run.
    ran: BTreeMap<String, u64>,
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
    id: String,
    revision: u64,
    name: String,
    start_with_pi: bool,
    editor: Editor,
    ran_revision: Option<u64>,
    live: Option<Live>,
}

impl App {
    /// Puts the parts together. The folder is for this Pi's own secret.
    pub fn new(setup: Setup, folder: &Path) -> Result<Self, ZonkError> {
        let modules = setup.runner.modules();
        let mut problems = setup.problems;
        problems.extend(setup.runner.board_problem().cloned());
        problems.extend(modules.problems.iter().cloned());
        problems.extend(setup.store.problems());
        Ok(Self {
            name: setup.name,
            class_code: ClassCode::new(setup.access, read_secret(folder)?),
            on_network: setup.on_network,
            blocks: editor_blocks(modules, &setup.sockets).to_string(),
            store: setup.store,
            runner: setup.runner,
            problems,
            pages: Mutex::default(),
        })
    }

    /// What went wrong while starting, with the detail, because whoever reads it has to fix it.
    pub(crate) fn problems(&self) -> Vec<(String, String)> {
        let problems = self.problems.iter();
        problems
            .map(|problem| (problem.message(), problem.to_string()))
            .collect()
    }

    /// Opens a project in a page. Returns it, and whether the page may change it.
    pub(crate) fn open(
        &self,
        id: &str,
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
            self.pages().editing.insert(id.to_owned(), holder);
            editor = Editor::You;
        }
        Ok((project, editor))
    }

    /// Lets others change the project that this page had open.
    pub(crate) fn close(&self, id: &str, page: &str) {
        let mut pages = self.pages();
        if pages
            .editing
            .get(id)
            .is_some_and(|(holder, _)| holder == page)
        {
            pages.editing.remove(id);
        }
    }

    fn editor(&self, id: &str, page: &str) -> Editor {
        match self.pages().editing.get(id) {
            Some((holder, _)) if holder == page => Editor::You,
            Some((_, heard)) if heard.elapsed() < PAGE_GONE => Editor::SomeoneElse,
            _ => Editor::Nobody,
        }
    }

    /// Notes that a page is still there.
    pub(crate) fn heard_from(&self, id: &str, page: &str) {
        if let Some((holder, heard)) = self.pages().editing.get_mut(id)
            && holder == page
        {
            *heard = Instant::now();
        }
    }

    /// Checks that a page may change a project. A page that lost its connection for a while may
    /// go on, unless someone else started in the meantime.
    pub(crate) fn check_editor(&self, id: &str, page: &str) -> Result<(), ZonkError> {
        match self.editor(id, page) {
            Editor::SomeoneElse => Err(ZonkError::OpenElsewhere),
            Editor::You | Editor::Nobody => Ok(()),
        }
    }

    /// Saves a page's blocks. If the page may not change the project, they become a checkpoint.
    pub(crate) fn save(
        &self,
        id: &str,
        page: &str,
        revision: u64,
        workspace: &RawValue,
    ) -> Result<u64, ZonkError> {
        if let Err(error) = self.check_editor(id, page) {
            self.store.keep_aside(id, workspace.get())?;
            return Err(error);
        }
        self.store.save(id, revision, workspace.get())
    }

    /// Runs the version that is on disk.
    pub(crate) fn run(&self, id: &str) -> Result<RunId, Failure> {
        let project = self.store.get(id)?;
        let run = self.start(id, &project.name, project.workspace.get())?;
        self.pages().ran.insert(id.to_owned(), project.revision);
        // Its blocks run whether or not the copy can be kept, for example in a newer Zonk's file.
        if let Err(error) = self.store.mark_run(&project) {
            tracing::warn!(%error, id, "the version that ran wasn't kept");
        }
        Ok(run)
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
        self.start(&project, "A tune", &workspace.to_string())
    }

    /// Stops the tune that this page is trying out.
    pub(crate) fn stop_tune(&self, page: &str) -> Result<(), ZonkError> {
        let project = format!("{TUNE_PROJECT}{page}");
        self.runner.stop_project(&project, StoppedBy::Stop)
    }

    fn start(&self, project: &str, name: &str, workspace: &str) -> Result<RunId, Failure> {
        let mut seed = [0; 8];
        getrandom::fill(&mut seed).map_err(|error| {
            tracing::error!(%error, "no random numbers");
            ZonkError::RunBroke
        })?;
        Ok(self.runner.start(Request {
            project,
            name,
            workspace,
            by: StartedBy::Zonk,
            seed: u64::from_be_bytes(seed),
        })?)
    }

    /// Stops a project if it is running, then moves it to the trash.
    pub(crate) fn delete(&self, id: &str, page: &str) -> Result<(), ZonkError> {
        self.check_editor(id, page)?;
        self.runner.stop_project(id, StoppedBy::Deleted)?;
        self.store.delete(id)
    }

    /// What one page should see now.
    pub(crate) fn seen(&self, page: &str, project: Option<&str>) -> Seen {
        let asked = project.map(String::from);
        let project = project.and_then(|id| {
            let summary = self.store.summary(id)?;
            Some(SeenProject {
                revision: summary.revision,
                name: summary.name,
                start_with_pi: summary.start_with_pi,
                editor: self.editor(id, page),
                ran_revision: self.pages().ran.get(id).copied(),
                live: self.runner.live(id),
                id: summary.id,
            })
        });
        Seen {
            running: self.runner.running(),
            asked,
            project,
        }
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

    fn pages(&self) -> MutexGuard<'_, Pages> {
        self.pages.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Pretends that a page went silent a while ago.
    #[cfg(test)]
    pub(crate) fn lose_page(&self, id: &str) {
        let long_ago = Instant::now().checked_sub(PAGE_GONE);
        if let Some((_, heard)) = self.pages().editing.get_mut(id) {
            *heard = long_ago.unwrap_or(*heard);
        }
    }
}
