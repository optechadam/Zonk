//! All the projects on this Pi.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde::{Serialize, de::DeserializeOwned};
use zonk_errors::{ProjectError, ZonkError};
use zonk_util::{
    files::{make_folder, sync_folder},
    log::log_failure,
    sync::{Changes, Watch, lock},
};

use crate::{
    ProjectId, StoreError,
    checkpoints::{Checkpoint, Checkpoints, Kind, Saved},
    files::{failed, names_in, read, read_if_there, write_text},
    log::{Entry, Log},
    project::{Blocks, FORMAT, Project, Settings, Summary, read_name, read_workspace},
    stamp::Stamp,
};

const MOST_PROJECTS: usize = 200;
const MOST_IN_TRASH: usize = 20;
const CHECKPOINT_EVERY: Duration = Duration::from_secs(600);
/// A project's settings: its name, its switch, its place in the start order and its last run.
const SETTINGS_FILE: &str = "settings.json";
/// A project's blocks, with their revision and when they changed.
const BLOCKS_FILE: &str = "blocks.json";
/// The one file a project was before format 2. It is read, and never written.
const OLD_FILE: &str = "project.json";

/// The part of a project that a change writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Its name, its switch, its place in the start order or its last run.
    Settings,
    /// Its blocks.
    Blocks,
    /// All of it, as when it is made.
    Both,
}

/// The projects on disk. One change happens at a time.
///
/// Lock order: a project's log file, then `unsaved`, then `known`, then `listed`. A thread that
/// holds one may take a later one, never an earlier one. Saving log lines holds the log file
/// while it writes, and takes `unsaved` and `known` for a moment each; a change holds `known` and
/// updates `listed`. Nothing holds `unsaved` while the card writes.
#[derive(Debug)]
pub struct Store {
    folder: PathBuf,
    /// Held for each change, while it is written. Third in the lock order.
    known: Mutex<Known>,
    /// A copy of the projects in `known`, kept up to date as each change is written. Pages look
    /// at it ten times a second, so it is never held while the card writes. Last in the lock
    /// order.
    listed: Mutex<BTreeMap<ProjectId, Summary>>,
    /// Log lines waiting to be written. Second in the lock order, after a log file.
    unsaved: Mutex<Unsaved>,
    /// Counts changes to what every page sees: the list of projects.
    changes: Changes,
    /// Counts the lines each project's log has had, for each project that has someone waiting.
    /// Only that project's pages show them. Never held with another lock.
    log_changes: Mutex<BTreeMap<ProjectId, Changes>>,
}

/// Log lines that are waiting to be saved, so that pages can see them at once.
#[derive(Debug, Default)]
struct Unsaved {
    /// Lines stay here until they are in the file, so a page always finds each line in one place.
    held: BTreeMap<ProjectId, Vec<Entry>>,
    /// How many lines each project has had since Zonk started.
    added: BTreeMap<ProjectId, u64>,
    /// Held while lines are added to a project's log file, and while it is read. First in the
    /// lock order.
    files: BTreeMap<ProjectId, Arc<Mutex<()>>>,
}

#[derive(Debug, Default)]
struct Known {
    projects: BTreeMap<ProjectId, Summary>,
    /// When each project last got a checkpoint, or was opened.
    copied: BTreeMap<ProjectId, Instant>,
    problems: Vec<ZonkError>,
}

impl Store {
    /// Opens the folder, and makes it if it isn't there. A damaged project comes back from its
    /// newest checkpoint. A project that can't be read for another reason, such as a card that
    /// fails for a moment, is left as it is and named in [`Store::problems`].
    pub fn open(folder: &Path) -> Result<Self, ZonkError> {
        let store = Self {
            folder: folder.to_owned(),
            known: Mutex::default(),
            listed: Mutex::default(),
            unsaved: Mutex::default(),
            changes: Changes::new(),
            log_changes: Mutex::default(),
        };
        for part in [store.projects(), store.trash()] {
            fs::create_dir_all(&part).map_err(|error| failed(&part, error))?;
        }
        let mut known = Known::default();
        for name in names_in(&store.projects())? {
            let Ok(id) = name.parse::<ProjectId>() else {
                let detail = format!("the folder {name} isn't named for a project");
                known
                    .problems
                    .push(ProjectError::Unreadable { detail }.into());
                continue;
            };
            let read = store.read(&id).or_else(|error| {
                if store.is_damaged(&id, &error) {
                    store.rescue(&id, error)
                } else {
                    Err(error)
                }
            });
            match read {
                Ok(project) => {
                    known.projects.insert(id, project.summary());
                }
                Err(error) => known.problems.push(error),
            }
        }
        *store.listed() = known.projects.clone();
        *store.known() = known;
        Ok(store)
    }

    /// A way to wait until the list of projects changes: one is made, renamed, saved, switched
    /// or deleted.
    #[must_use]
    pub fn changes(&self) -> Watch {
        self.changes.watch()
    }

    /// A way to wait until one project's log has had another line. A line in another project's
    /// log doesn't wake whoever waits here.
    #[must_use]
    pub fn log_changes(&self, id: &ProjectId) -> Watch {
        let mut waiting = lock(&self.log_changes);
        // Whoever stopped waiting for another project is forgotten here.
        waiting.retain(|_, changes| changes.is_watched());
        waiting.entry(id.to_owned()).or_default().watch()
    }

    /// What went wrong while opening, for the status page.
    #[must_use]
    pub fn problems(&self) -> Vec<ZonkError> {
        self.known().problems.clone()
    }

    /// Every project, the last one changed first.
    #[must_use]
    pub fn list(&self) -> Vec<Summary> {
        let mut all: Vec<Summary> = self.listed().values().cloned().collect();
        all.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.name.cmp(&b.name)));
        all
    }

    /// One project without its blocks. `None` if there is no such project.
    #[must_use]
    pub fn summary(&self, id: &ProjectId) -> Option<Summary> {
        self.listed().get(id).cloned()
    }

    /// One project with its blocks.
    pub fn get(&self, id: &ProjectId) -> Result<Project, ZonkError> {
        // Read without holding up changes while the card is slow. Each change replaces a whole
        // file, and nothing is in both files, so the read finds each part as it was before a
        // change or after it.
        self.summary(id).ok_or(StoreError::ProjectMissing)?;
        self.read(id).map_err(|error| match self.summary(id) {
            Some(_) => error,
            None => StoreError::ProjectMissing.into(),
        })
    }

    /// Makes a project. A name that is taken gets a number after it.
    pub fn create(&self, name: &str, workspace: &str) -> Result<Project, ZonkError> {
        let name = read_name(name)?;
        let workspace = read_workspace(workspace)?;
        let mut known = self.known();
        if known.projects.len() >= MOST_PROJECTS {
            return Err(StoreError::TooManyProjects {
                most: MOST_PROJECTS,
            }
            .into());
        }
        let mut project = Project {
            format: FORMAT,
            id: ProjectId::random()?,
            name: free_name(&known, &name)?,
            revision: 1,
            start_with_pi: false,
            start_place: 0,
            last_run: None,
            changed: Stamp::now(),
            workspace,
        };
        let folder = self.folder_of(&project.id);
        // The folder is synced into `projects/`, so a power cut just after can't lose it.
        if let Err(error) = make_folder(&folder) {
            if error.kind() != ErrorKind::AlreadyExists {
                log_failure(
                    fs::remove_dir_all(&folder),
                    "a half-made project wasn't cleared away",
                );
            }
            return Err(failed(&folder, error).into());
        }
        if let Err(error) = self.write(&mut known, &mut project, Part::Both) {
            // Without its files, the folder is nothing. Left behind, it only takes up room.
            log_failure(
                fs::remove_dir_all(&folder),
                "a half-made project wasn't cleared away",
            );
            return Err(error);
        }
        Ok(project)
    }

    /// Makes a copy of a project under this name, with an ID of its own and the blocks the
    /// project has now. The copy starts fresh: no checkpoints, an empty log, and it doesn't
    /// start with the Pi. The project it copies isn't changed, and a name that is taken gets a
    /// number after it. `ProjectNewer` if a newer Zonk made the project, because a copy written
    /// by this one would lose what the newer one added.
    pub fn duplicate(&self, id: &ProjectId, name: &str) -> Result<Project, ZonkError> {
        let original = self.get(id)?;
        if original.format > FORMAT {
            return Err(StoreError::ProjectNewer {
                format: original.format,
            }
            .into());
        }
        self.create(name, original.workspace.get())
    }

    /// Saves blocks that were changed from `base`, the revision the page had. Returns the new
    /// revision. `ProjectChanged` if there is a newer one; the blocks are then a checkpoint.
    pub fn save(&self, id: &ProjectId, base: u64, workspace: &str) -> Result<u64, ZonkError> {
        let workspace = read_workspace(workspace)?;
        let mut known = self.known();
        let mut project = self.read_to_change(&known, id)?;
        if project.workspace.get() == workspace.get() {
            return Ok(project.revision);
        }
        if base != project.revision {
            let other = Project {
                workspace,
                ..project
            };
            self.copy(&mut known, &other, Kind::OtherPage, None)?;
            return Err(StoreError::ProjectChanged.into());
        }
        let last_copy = *known
            .copied
            .entry(id.to_owned())
            .or_insert_with(Instant::now);
        project.workspace = workspace;
        project.revision = project.revision.saturating_add(1);
        project.changed = Stamp::now();
        self.write(&mut known, &mut project, Part::Blocks)?;
        if last_copy.elapsed() >= CHECKPOINT_EVERY {
            self.copy(&mut known, &project, Kind::Time, None)?;
        }
        Ok(project.revision)
    }

    /// Keeps blocks from a page that may no longer change the project, as a checkpoint.
    pub fn keep_aside(&self, id: &ProjectId, workspace: &str) -> Result<(), ZonkError> {
        let workspace = read_workspace(workspace)?;
        let mut known = self.known();
        let project = self.read_to_change(&known, id)?;
        if project.workspace.get() != workspace.get() {
            let other = Project {
                workspace,
                ..project
            };
            self.copy(&mut known, &other, Kind::OtherPage, None)?;
        }
        Ok(())
    }

    /// Gives a project another name.
    pub fn rename(&self, id: &ProjectId, name: &str) -> Result<(), ZonkError> {
        let name = read_name(name)?;
        let mut known = self.known();
        let mut project = self.read_to_change(&known, id)?;
        if name_taken(&known, &name, Some(id)) {
            return Err(StoreError::NameTaken { name }.into());
        }
        project.name = name;
        self.write(&mut known, &mut project, Part::Settings)
    }

    /// Switches "Run when the Pi turns on". The last one switched on starts last.
    pub fn set_start_with_pi(&self, id: &ProjectId, on: bool) -> Result<(), ZonkError> {
        let mut known = self.known();
        let mut project = self.read_to_change(&known, id)?;
        if project.start_with_pi == on {
            return Ok(());
        }
        let places = known.projects.values().map(|other| other.start_place);
        project.start_place = places.max().unwrap_or_default().saturating_add(1);
        project.start_with_pi = on;
        self.write(&mut known, &mut project, Part::Settings)
    }

    /// Puts the projects that run when the Pi turns on in this order. `ids` must name each of
    /// them once, or nothing changes and it's `StartsChanged`: another page may have changed them.
    pub fn set_start_order(&self, ids: &[ProjectId]) -> Result<(), ZonkError> {
        let mut known = self.known();
        let starting: BTreeSet<ProjectId> = known
            .projects
            .iter()
            .filter(|(_, found)| found.start_with_pi)
            .map(|(id, _)| id.clone())
            .collect();
        let asked: BTreeSet<ProjectId> = ids.iter().cloned().collect();
        if asked.len() != ids.len() || asked != starting {
            return Err(StoreError::StartsChanged.into());
        }
        // The places each changed project had, to put back if a later write fails.
        let mut changed: Vec<(ProjectId, u64)> = Vec::new();
        for (place, id) in (1_u64..).zip(ids) {
            let moved = self.read_to_change(&known, id).and_then(|mut project| {
                let was = project.start_place;
                if was != place {
                    project.start_place = place;
                    self.write(&mut known, &mut project, Part::Settings)?;
                    changed.push((id.clone(), was));
                }
                Ok(())
            });
            if let Err(error) = moved {
                for (id, was) in changed.iter().rev() {
                    let back = self.read_to_change(&known, id).and_then(|mut project| {
                        project.start_place = *was;
                        self.write(&mut known, &mut project, Part::Settings)
                    });
                    if let Err(error) = back {
                        tracing::warn!(%error, "a project's start place wasn't put back");
                    }
                }
                return Err(error);
            }
        }
        Ok(())
    }

    /// The projects that run when the Pi turns on, in the order they start in. Two with the same
    /// place, which only a change cut short by a power cut leaves, go by their IDs, so the order
    /// is the same from one start to the next.
    #[must_use]
    pub fn starting_with_pi(&self) -> Vec<Summary> {
        let known = self.known();
        let on = known.projects.values().filter(|found| found.start_with_pi);
        let mut on: Vec<Summary> = on.cloned().collect();
        on.sort_by(|one, other| (one.start_place, &one.id).cmp(&(other.start_place, &other.id)));
        on
    }

    /// A project as it was when ZONK! was last pressed. `NeverRun` if it never was, or if that
    /// version is gone or can't be read: pressing ZONK! again is what helps then too.
    pub fn last_run(&self, id: &ProjectId) -> Result<Project, ZonkError> {
        let known = self.known();
        check_known(&known, id)?;
        let project = self.read(id)?;
        let number = project.last_run.ok_or(StoreError::NeverRun)?;
        let workspace = match self.checkpoints_of(id).get(number) {
            Ok(saved) => saved.workspace,
            Err(StoreError::CheckpointMissing) => return Err(StoreError::NeverRun.into()),
            Err(other) => return Err(other.into()),
        };
        Ok(Project {
            workspace,
            ..project
        })
    }

    /// A project's checkpoints, newest first.
    pub fn checkpoints(&self, id: &ProjectId) -> Result<Vec<Checkpoint>, ZonkError> {
        let known = self.known();
        check_known(&known, id)?;
        Ok(self.checkpoints_of(id).list()?)
    }

    /// Keeps a copy of a project's blocks. Returns its number.
    pub fn checkpoint(
        &self,
        id: &ProjectId,
        kind: Kind,
        name: Option<&str>,
    ) -> Result<u64, ZonkError> {
        let name = name.map(read_name).transpose()?;
        let mut known = self.known();
        let project = self.read_to_change(&known, id)?;
        self.copy(&mut known, &project, kind, name)
    }

    /// Keeps a copy of the version that was just run. The Pi will start with this one.
    pub fn mark_run(&self, ran: &Project) -> Result<u64, ZonkError> {
        let mut known = self.known();
        let mut project = self.read_to_change(&known, &ran.id)?;
        let number = self.copy(&mut known, ran, Kind::Run, None)?;
        if project.last_run != Some(number) {
            project.last_run = Some(number);
            self.write(&mut known, &mut project, Part::Settings)?;
        }
        Ok(number)
    }

    /// Puts a checkpoint's blocks back. The blocks from before become a checkpoint first.
    pub fn go_back(&self, id: &ProjectId, number: u64) -> Result<Project, ZonkError> {
        let mut known = self.known();
        let mut project = self.read_to_change(&known, id)?;
        let saved = self.checkpoints_of(id).get(number)?;
        self.copy(&mut known, &project, Kind::Before, None)?;
        project.workspace = saved.workspace;
        project.revision = project.revision.saturating_add(1);
        project.changed = Stamp::now();
        self.write(&mut known, &mut project, Part::Blocks)?;
        Ok(project)
    }

    /// Moves a project to the trash, which keeps the last 20.
    pub fn delete(&self, id: &ProjectId) -> Result<(), ZonkError> {
        // A log line being written keeps a file open in the folder, and Windows can't move a
        // folder with an open file in it. The log's lock comes before `known`, as in `save_held`.
        let file = self.log_file(id);
        let _writing = lock(&file);
        let mut known = self.known();
        check_known(&known, id)?;
        let trash = names_in(&self.trash())?;
        let number = trash.iter().filter_map(|name| trash_number(name)).max();
        let number = number.map_or(1, |last| last.saturating_add(1));
        let (from, to) = (
            self.folder_of(id),
            self.trash().join(format!("{number:08}-{id}")),
        );
        move_folder(&from, &to)?;
        known.projects.remove(id);
        self.listed().remove(id);
        self.changes.changed();
        known.copied.remove(id);
        let extra = trash.len().saturating_add(1).saturating_sub(MOST_IN_TRASH);
        for old in trash.iter().take(extra) {
            let old = self.trash().join(old);
            fs::remove_dir_all(&old).map_err(|error| failed(&old, error))?;
        }
        Ok(())
    }

    /// The projects in the trash, the last one deleted first.
    pub fn deleted(&self) -> Result<Vec<Summary>, ZonkError> {
        let _one_at_a_time = self.known();
        let names = names_in(&self.trash())?;
        let found = names.iter().rev();
        Ok(found
            .filter_map(|name| {
                let read = read_project(&self.trash().join(name));
                log_failure(read, "a deleted project was left out")
            })
            .map(|project| project.summary())
            .collect())
    }

    /// Takes a project out of the trash. If its name is taken by now, it gets a number.
    pub fn undelete(&self, id: &ProjectId) -> Result<Summary, ZonkError> {
        let mut known = self.known();
        if known.projects.len() >= MOST_PROJECTS {
            return Err(StoreError::TooManyProjects {
                most: MOST_PROJECTS,
            }
            .into());
        }
        let name = &self.name_in_trash(id)?;
        let mut project = with_id(read_project(&self.trash().join(name))?, id)?;
        // Writing it back in this format would lose what the newer Zonk added.
        if project.format > FORMAT {
            return Err(StoreError::TrashedProjectNewer {
                format: project.format,
            }
            .into());
        }
        project.name = free_name(&known, &project.name)?;
        // Coming back from the trash shouldn't also make it run the next time the Pi turns on.
        project.start_with_pi = false;
        // The new settings are written while it is still in the trash, and the move is one
        // rename, so a failure or a power cut leaves it whole on one side or the other.
        let in_trash = self.trash().join(name);
        self.write_into(&known, &in_trash, &mut project, Part::Settings)?;
        move_folder(&in_trash, &self.folder_of(id))?;
        self.note_listed(&mut known, &project);
        Ok(project.summary())
    }

    /// Removes a deleted project for good. `ProjectMissing` if it isn't in the trash; a project
    /// that was never deleted is never touched.
    pub fn remove_deleted(&self, id: &ProjectId) -> Result<(), ZonkError> {
        let _one_at_a_time = self.known();
        let folder = self.trash().join(self.name_in_trash(id)?);
        fs::remove_dir_all(&folder).map_err(|error| failed(&folder, error))?;
        self.changes.changed();
        Ok(())
    }

    /// Removes every deleted project for good. Returns how many there were.
    pub fn empty_trash(&self) -> Result<usize, ZonkError> {
        let _one_at_a_time = self.known();
        let names = names_in(&self.trash())?;
        for name in &names {
            let folder = self.trash().join(name);
            fs::remove_dir_all(&folder).map_err(|error| failed(&folder, error))?;
        }
        if !names.is_empty() {
            self.changes.changed();
        }
        Ok(names.len())
    }

    /// The name of a deleted project's folder in the trash. `ProjectMissing` if it isn't there.
    fn name_in_trash(&self, id: &ProjectId) -> Result<String, ZonkError> {
        let names = names_in(&self.trash())?;
        let found = names.into_iter().find(|name| {
            name.split_once('-')
                .is_some_and(|(_, found)| found == id.as_str())
        });
        Ok(found.ok_or(StoreError::ProjectMissing)?)
    }

    /// The project's log. `ProjectMissing` if there is no such project. Only the store writes
    /// it, while it holds the log file's lock.
    pub(crate) fn log(&self, id: &ProjectId) -> Result<Log, ZonkError> {
        check_known(&self.known(), id)?;
        Ok(Log::in_folder(self.folder_of(id)))
    }

    /// Keeps a log line until [`Store::save_held`] saves it. It is in the log at once.
    pub fn hold(&self, id: &ProjectId, entry: Entry) {
        let mut unsaved = self.unsaved();
        unsaved.held.entry(id.to_owned()).or_default().push(entry);
        *unsaved.added.entry(id.to_owned()).or_default() += 1;
        drop(unsaved);
        if let Some(changes) = lock(&self.log_changes).get(id) {
            changes.changed();
        }
    }

    /// Saves every line that is held. Gives back the projects whose log couldn't be written.
    /// Lines for a project that is gone are dropped. Lines that can't be written are dropped
    /// too, so a broken card doesn't fill the memory.
    pub fn save_held(&self) -> Vec<(ProjectId, ZonkError)> {
        let waiting: Vec<ProjectId> = self.unsaved().held.keys().cloned().collect();
        let mut failed = Vec::new();
        for id in waiting {
            let file = self.log_file(&id);
            let _writing = lock(&file);
            let entries = self.unsaved().held.get(&id).cloned().unwrap_or_default();
            let added = self.log(&id).and_then(|log| Ok(log.add(&entries)?));
            // Lines held while these were written stay, for the next time.
            let mut unsaved = self.unsaved();
            if let Some(held) = unsaved.held.get_mut(&id) {
                held.drain(..entries.len().min(held.len()));
                if held.is_empty() {
                    unsaved.held.remove(&id);
                }
            }
            match added {
                Ok(()) => {}
                Err(error) if error.downcast_ref() == Some(&StoreError::ProjectMissing) => {
                    unsaved.files.remove(&id);
                }
                Err(error) => failed.push((id, error)),
            }
        }
        failed
    }

    /// Adds one line to a project's log and saves it at once. `ProjectMissing` if there is no
    /// such project.
    pub fn write_line(&self, id: &ProjectId, entry: Entry) -> Result<(), ZonkError> {
        let file = self.log_file(id);
        let writing = lock(&file);
        // Looked for with the log held, so a project deleted meanwhile is missing, not a file
        // that can't be written.
        let log = self.log(id)?;
        log.add(&[entry])?;
        // Counted before the file is let go, so a page that reads the line knows it is new.
        *self.unsaved().added.entry(id.to_owned()).or_default() += 1;
        drop(writing);
        if let Some(changes) = lock(&self.log_changes).get(id) {
            changes.changed();
        }
        Ok(())
    }

    /// The lock on a project's log file.
    fn log_file(&self, id: &ProjectId) -> Arc<Mutex<()>> {
        Arc::clone(self.unsaved().files.entry(id.clone()).or_default())
    }

    /// The newest lines of a project's log, oldest first, with the ones still held.
    /// `ProjectMissing` if there is no such project.
    pub fn newest_lines(&self, id: &ProjectId, most: usize) -> Result<Vec<Entry>, ZonkError> {
        // A line is held until it is in the file, and the file doesn't change while it is read,
        // so each line is found once.
        let log = self.log(id)?;
        let file = self.log_file(id);
        let _reading = lock(&file);
        let mut lines = log.newest(most)?;
        let unsaved = self.unsaved();
        lines.extend(unsaved.held.get(id).into_iter().flatten().cloned());
        let extra = lines.len().saturating_sub(most);
        lines.drain(..extra);
        Ok(lines)
    }

    /// How many lines a project's log has had since Zonk started, so a page knows to look again.
    pub fn lines_added(&self, id: &ProjectId) -> u64 {
        self.unsaved().added.get(id).copied().unwrap_or_default()
    }

    fn known(&self) -> MutexGuard<'_, Known> {
        lock(&self.known)
    }

    fn listed(&self) -> MutexGuard<'_, BTreeMap<ProjectId, Summary>> {
        lock(&self.listed)
    }

    fn unsaved(&self) -> MutexGuard<'_, Unsaved> {
        lock(&self.unsaved)
    }

    fn projects(&self) -> PathBuf {
        self.folder.join("projects")
    }

    fn trash(&self) -> PathBuf {
        self.folder.join("trash")
    }

    fn folder_of(&self, id: &ProjectId) -> PathBuf {
        self.projects().join(id.as_str())
    }

    fn checkpoints_of(&self, id: &ProjectId) -> Checkpoints {
        Checkpoints::of(&self.folder_of(id))
    }

    fn read(&self, id: &ProjectId) -> Result<Project, ZonkError> {
        with_id(read_project(&self.folder_of(id))?, id)
    }

    fn read_to_change(&self, known: &Known, id: &ProjectId) -> Result<Project, ZonkError> {
        check_known(known, id)?;
        let project = self.read(id)?;
        if project.format > FORMAT {
            return Err(StoreError::ProjectNewer {
                format: project.format,
            }
            .into());
        }
        Ok(project)
    }

    /// Writes the part of a project that changed, making room if the card is full. A project that
    /// was still one file, from before format 2, is written as two.
    fn write(&self, known: &mut Known, project: &mut Project, part: Part) -> Result<(), ZonkError> {
        let folder = self.folder_of(&project.id);
        self.write_into(known, &folder, project, part)?;
        self.note_listed(known, project);
        Ok(())
    }

    /// Writes the part of a project that changed into this folder, without listing it.
    fn write_into(
        &self,
        known: &Known,
        folder: &Path,
        project: &mut Project,
        part: Part,
    ) -> Result<(), ZonkError> {
        let was_one_file = project.format < FORMAT;
        let part = if was_one_file { Part::Both } else { part };
        project.format = FORMAT;
        // The blocks go first. Until its settings are written too, a project that was one file
        // is still read from that file, so a crash between the two loses nothing.
        if part != Part::Settings {
            let file = folder.join(BLOCKS_FILE);
            self.write_file(known, project, &file, &project.blocks())?;
        }
        if part != Part::Blocks {
            let file = folder.join(SETTINGS_FILE);
            self.write_file(known, project, &file, &project.settings())?;
        }
        if was_one_file {
            // The settings file is the one that is read from now on. Left behind, the old file
            // only takes up room.
            log_failure(
                remove_if_there(&folder.join(OLD_FILE)),
                "a project's file from an older Zonk wasn't cleared away",
            );
        }
        Ok(())
    }

    /// Lists a project as it is now, and tells whoever is waiting.
    fn note_listed(&self, known: &mut Known, project: &Project) {
        let id = project.id.clone();
        known.projects.insert(id.clone(), project.summary());
        self.listed().insert(id, project.summary());
        self.changes.changed();
    }

    /// Writes one of a project's files whole, making room if the card is full.
    fn write_file(
        &self,
        known: &Known,
        project: &Project,
        file: &Path,
        holds: &impl Serialize,
    ) -> Result<(), ZonkError> {
        let text = serde_json::to_string(holds).map_err(|error| failed(file, error.into()))?;
        loop {
            #[cfg(test)]
            let written = tests::pretend_full(file).map_or_else(|| write_text(file, &text), Err);
            #[cfg(not(test))]
            let written = write_text(file, &text);
            match written {
                Err(StoreError::StorageFull { .. }) if self.make_room(known, project)? => {}
                done => return Ok(done?),
            }
        }
    }

    /// Removes one old automatic checkpoint. Returns whether there was one. The checkpoint each
    /// project's settings name as its last run is kept, and so is the one `writing` is about to
    /// name: a run being marked names its new checkpoint only once its settings are written.
    fn make_room(&self, known: &Known, writing: &Project) -> Result<bool, ZonkError> {
        for (id, summary) in &known.projects {
            let next = writing.last_run.filter(|_| *id == writing.id);
            let keep: Vec<u64> = summary.last_run.into_iter().chain(next).collect();
            if self.checkpoints_of(id).remove_oldest(&keep)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn copy(
        &self,
        known: &mut Known,
        project: &Project,
        kind: Kind,
        name: Option<String>,
    ) -> Result<u64, ZonkError> {
        let saved = Saved {
            kind,
            name,
            project: project.name.clone(),
            made: Stamp::now(),
            workspace: project.workspace.clone(),
        };
        let number = self
            .checkpoints_of(&project.id)
            .add(saved, project.last_run)?;
        known.copied.insert(project.id.clone(), Instant::now());
        Ok(number)
    }

    /// Whether a project that can't be read is damaged: a file of its isn't a project, or is
    /// gone. Any other failure may pass, and a rescue could cost the project its settings.
    fn is_damaged(&self, id: &ProjectId, error: &ZonkError) -> bool {
        matches!(error.downcast_ref(), Some(ProjectError::Unreadable { .. }))
            || files_gone(&self.folder_of(id))
    }

    /// Brings a damaged project back. Whichever of its two files can still be read is kept, and
    /// a checkpoint stands in for the other: blocks from the checkpoint keep the project's name
    /// and its switch, and settings from it keep the newest blocks. Lost blocks come from the
    /// newest checkpoint of the project's own, not blocks another page was turned down with,
    /// unless there is nothing else; lost settings come from the newest checkpoint of any kind.
    /// The checkpoint doesn't say whether the project started with the Pi, so with its settings
    /// lost it doesn't, until it is switched on again.
    fn rescue(&self, id: &ProjectId, error: ZonkError) -> Result<Project, ZonkError> {
        let folder = self.folder_of(id);
        let settings = read_part::<Settings>(&folder, SETTINGS_FILE)
            .filter(|settings| settings.id == *id && settings.format <= FORMAT);
        let blocks = read_part::<Blocks>(&folder, BLOCKS_FILE);
        let checkpoints = self.checkpoints_of(id);
        let Some((number, saved)) = checkpoints.to_rescue_from(blocks.is_none())? else {
            return Err(error);
        };
        // What can't be used is kept for someone to look at, so it is never written over. It
        // may also not be there.
        let unused = [
            (OLD_FILE, true),
            (SETTINGS_FILE, settings.is_none()),
            (BLOCKS_FILE, blocks.is_none()),
        ];
        for (name, _) in unused.iter().filter(|(_, unused)| *unused) {
            put_aside(&folder, name)?;
        }
        let settings = settings.unwrap_or_else(|| Settings {
            format: FORMAT,
            id: id.to_owned(),
            name: saved.project,
            start_with_pi: false,
            start_place: 0,
            last_run: None,
        });
        let blocks = blocks.unwrap_or(Blocks {
            revision: number,
            changed: saved.made,
            workspace: saved.workspace,
        });
        let mut project = Project::from_files(settings, blocks);
        self.write(&mut Known::default(), &mut project, Part::Both)?;
        Ok(project)
    }
}

/// Reads a project from its folder: its two files, or the one file it was before format 2.
fn read_project(folder: &Path) -> Result<Project, ZonkError> {
    // Twice, because a project being written as two files for the first time loses its old
    // file just after it gets its settings, and a read may come between the two looks here.
    for _ in 0..2 {
        if let Some(settings) = read_if_there(&folder.join(SETTINGS_FILE))? {
            let settings = parse(folder, SETTINGS_FILE, &settings)?;
            let blocks = read(&folder.join(BLOCKS_FILE))?;
            let blocks = parse(folder, BLOCKS_FILE, &blocks)?;
            return Ok(Project::from_files(settings, blocks));
        }
        if let Some(whole) = read_if_there(&folder.join(OLD_FILE))? {
            return parse(folder, OLD_FILE, &whole);
        }
    }
    let settings = folder.join(SETTINGS_FILE);
    Err(failed(&settings, ErrorKind::NotFound.into()).into())
}

/// One of a project's files, read from its text.
fn parse<T: DeserializeOwned>(folder: &Path, name: &str, text: &str) -> Result<T, ZonkError> {
    Ok(
        serde_json::from_str(text).map_err(|error| ProjectError::Unreadable {
            detail: format!("{}: {error}", folder.join(name).display()),
        })?,
    )
}

/// One of a project's files, if it is there and can be read.
fn read_part<T: DeserializeOwned>(folder: &Path, name: &str) -> Option<T> {
    let text = fs::read_to_string(folder.join(name)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Whether a file that a project needs isn't there: its blocks, or both its settings and the
/// one file of an older Zonk.
fn files_gone(folder: &Path) -> bool {
    let gone = |name: &str| matches!(folder.join(name).try_exists(), Ok(false));
    if gone(SETTINGS_FILE) {
        gone(OLD_FILE)
    } else {
        gone(BLOCKS_FILE)
    }
}

/// Moves a damaged file out of the way, under a name that says so. It may not be there.
fn put_aside(folder: &Path, name: &str) -> Result<(), StoreError> {
    let file = folder.join(name);
    let aside = folder.join(name.replace(".json", ".damaged.json"));
    match fs::rename(&file, aside) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(&file, error)),
        _ => Ok(()),
    }
}

/// Removes a file. It may not be there.
fn remove_if_there(file: &Path) -> Result<(), StoreError> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(file, error)),
        _ => Ok(()),
    }
}

fn move_folder(from: &Path, to: &Path) -> Result<(), StoreError> {
    fs::rename(from, to)
        .and_then(|()| to.parent().map_or(Ok(()), sync_folder))
        .and_then(|()| from.parent().map_or(Ok(()), sync_folder))
        .map_err(|error| failed(from, error))
}

/// The project, if it is the one its folder is named for.
fn with_id(project: Project, id: &ProjectId) -> Result<Project, ZonkError> {
    if project.id == *id {
        Ok(project)
    } else {
        Err(ProjectError::Unreadable {
            detail: format!("{id} has the ID of {}", project.id),
        }
        .into())
    }
}

fn trash_number(name: &str) -> Option<u64> {
    name.split_once('-')?.0.parse().ok()
}

fn check_known(known: &Known, id: &ProjectId) -> Result<(), StoreError> {
    if known.projects.contains_key(id) {
        Ok(())
    } else {
        Err(StoreError::ProjectMissing)
    }
}

fn name_taken(known: &Known, name: &str, except: Option<&ProjectId>) -> bool {
    let name = name.to_lowercase();
    let mut others = known.projects.values();
    others.any(|other| Some(&other.id) != except && other.name.to_lowercase() == name)
}

/// The name itself, or with the first number that makes it different from the others.
fn free_name(known: &Known, name: &str) -> Result<String, StoreError> {
    if !name_taken(known, name, None) {
        return Ok(name.to_owned());
    }
    let numbered = (2..).map(|number: u32| {
        let end = format!(" {number}");
        let room = crate::project::LONGEST_NAME.saturating_sub(end.len());
        let start: String = name.chars().take(room).collect();
        format!("{}{end}", start.trim_end())
    });
    numbered
        .take(MOST_PROJECTS.saturating_add(1))
        .find(|name| !name_taken(known, name, None))
        .ok_or_else(|| StoreError::NameTaken { name: name.into() })
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use std::io::Write as _;

    use zonk_util::log::logged;

    use crate::{EntryKind, log::MOST_BYTES};

    use super::*;

    const EMPTY: &str = "{}";

    /// An ID no project in a test has.
    fn nobody() -> ProjectId {
        id_of(0)
    }

    fn id_of(number: usize) -> ProjectId {
        format!("{number:032x}").parse().unwrap()
    }

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path()).unwrap();
        (folder, store)
    }

    thread_local! {
        /// How many more of a project's files this thread's writes find the card full for.
        static FULL_FOR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    /// Makes the card look full to the next `writes` writes of a project's files on this thread.
    fn fill_card(writes: u32) {
        FULL_FOR.set(writes);
    }

    /// The error a full card gives, while the card looks full.
    pub(super) fn pretend_full(file: &Path) -> Option<StoreError> {
        let left = FULL_FOR.get();
        FULL_FOR.set(left.saturating_sub(1));
        (left > 0).then(|| failed(file, ErrorKind::StorageFull.into()))
    }

    fn is_full(result: &Result<u64, ZonkError>) -> bool {
        matches!(
            result.as_ref().err().and_then(ZonkError::downcast_ref),
            Some(StoreError::StorageFull { .. })
        )
    }

    fn numbers(store: &Store, id: &ProjectId) -> Vec<u64> {
        let all = store.checkpoints(id).unwrap();
        all.iter().map(|checkpoint| checkpoint.number).collect()
    }

    // Named pipes make a read or a write wait, as Linux, which runs the store on the Pi, does
    // with them. Windows has none, and macOS lets a pipe be synced.
    /// Swaps a project's settings file for a pipe, so that reading it waits until the test writes
    /// to it.
    /// Returns the file's text, to write.
    #[cfg(target_os = "linux")]
    fn slow_file(store: &Store, id: &ProjectId) -> (PathBuf, String) {
        let path = store.folder_of(id).join(SETTINGS_FILE);
        let text = fs::read_to_string(&path).unwrap();
        fs::remove_file(&path).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&path).status();
        assert!(made.unwrap().success());
        (path, text)
    }

    /// Opens a pipe to write to it. This waits until a read has started.
    #[cfg(target_os = "linux")]
    fn when_read_starts(pipe: &Path) -> fs::File {
        fs::OpenOptions::new().write(true).open(pipe).unwrap()
    }

    /// What a change done on another thread gives back, or `None` if it took longer than
    /// five seconds.
    #[cfg(target_os = "linux")]
    fn within<'scope, T: Send + 'scope>(
        scope: &'scope std::thread::Scope<'scope, '_>,
        change: impl FnOnce() -> T + Send + 'scope,
    ) -> Option<T> {
        let (done, result) = std::sync::mpsc::channel();
        scope.spawn(move || done.send(change()).unwrap_or_default());
        result.recv_timeout(Duration::from_secs(5)).ok()
    }

    /// Changes a project's settings file into one that a newer Zonk wrote.
    fn make_newer(folder: &Path) {
        let file = folder.join(SETTINGS_FILE);
        let text = fs::read_to_string(&file).unwrap();
        let newer = text.replace("\"format\":2", "\"format\":3,\"new\":true");
        assert_ne!(newer, text);
        fs::write(&file, newer).unwrap();
    }

    /// Makes a project as a Zonk before format 2 saved it: one file. Returns its ID.
    fn one_file_project(store: &Store, number: usize, name: &str, blocks: &str) -> ProjectId {
        let id = id_of(number);
        let folder = store.folder_of(&id);
        fs::create_dir(&folder).unwrap();
        let text = format!(
            r#"{{"format":1,"id":"{id}","name":"{name}","revision":7,"start_with_pi":true,"start_place":1,"last_run":null,"changed":{},"workspace":{blocks}}}"#,
            serde_json::to_string(&Stamp::now()).unwrap()
        );
        fs::write(folder.join(OLD_FILE), text).unwrap();
        id
    }

    /// The names of the files in a project's folder, in order.
    fn files_of(store: &Store, id: &ProjectId) -> Vec<String> {
        let mut names = names_in(&store.folder_of(id)).unwrap();
        names.retain(|name| name.ends_with(".json"));
        names
    }

    fn names(list: &[Summary]) -> Vec<&str> {
        list.iter().map(|project| project.name.as_str()).collect()
    }

    /// Long enough for a delete that isn't waiting to have moved the folder.
    const A_WHILE: std::time::Duration = std::time::Duration::from_millis(300);

    #[test]
    fn a_delete_waits_for_a_log_line_being_written_to_its_folder() {
        let (_folder, store) = store();
        let id = store.create("Doorbell", EMPTY).unwrap().id;
        let file = store.log_file(&id);
        let writing = lock(&file);
        std::thread::scope(|scope| {
            let deleting = scope.spawn(|| store.delete(&id));
            std::thread::sleep(A_WHILE);
            assert!(!deleting.is_finished(), "the delete waits for the log");
            assert!(store.folder_of(&id).exists());
            drop(writing);
            assert_eq!(deleting.join().unwrap(), Ok(()));
        });
        assert!(!store.folder_of(&id).exists());
        assert_eq!(store.deleted().unwrap().len(), 1);
    }

    #[test]
    fn lines_and_deletes_at_the_same_time_leave_the_log_whole_in_the_trash() {
        let (_folder, store) = store();
        for round in 0..5 {
            let id = store
                .create(&format!("Doorbell {round}"), EMPTY)
                .unwrap()
                .id;
            store.hold(&id, line("held"));
            let both = std::sync::Barrier::new(3);
            std::thread::scope(|scope| {
                let writing = scope.spawn(|| {
                    both.wait();
                    store.write_line(&id, line("written"))
                });
                let saving = scope.spawn(|| {
                    both.wait();
                    store.save_held()
                });
                both.wait();
                assert_eq!(store.delete(&id), Ok(()), "round {round}");
                // A line is written before the delete or found the project missing, never a
                // file that couldn't be written.
                match writing.join().unwrap() {
                    Ok(()) => {}
                    Err(error) => assert_eq!(error, StoreError::ProjectMissing.into()),
                }
                assert_eq!(saving.join().unwrap(), []);
            });
            assert!(!store.folder_of(&id).exists(), "round {round}");
        }
    }

    fn line(text: &str) -> Entry {
        Entry {
            seconds: 0.5,
            when: Stamp::default(),
            kind: EntryKind::Wrote,
            text: text.into(),
            detail: None,
            block: None,
        }
    }

    fn texts(lines: &[Entry]) -> Vec<&str> {
        lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn saving_log_lines_and_changing_projects_at_once_never_wait_on_each_other() {
        const TURNS: usize = 30;
        let (_folder, store) = store();
        let id = store.create("Doorbell", EMPTY).unwrap().id;
        let store = std::sync::Arc::new(store);
        // Each thread says so after every turn. Locks that wait on each other stop both for
        // good, while a busy computer or a slow card only makes the turns take longer, so the
        // test looks for a long time with no turn at all, not at how long they take together.
        let (turned, turns) = std::sync::mpsc::channel();
        // Saving lines takes `unsaved` then `known`; a change takes `known` then `listed`. In
        // the wrong order, these two would sooner or later each hold what the other waits for.
        let lines = {
            let (store, id, turned) = (std::sync::Arc::clone(&store), id.clone(), turned.clone());
            std::thread::spawn(move || {
                for _ in 0..TURNS {
                    store.hold(&id, line("ring"));
                    assert_eq!(store.save_held(), []);
                    assert!(!store.newest_lines(&id, 5).unwrap().is_empty());
                    turned.send("lines").unwrap();
                }
            })
        };
        let changes = std::thread::spawn(move || {
            for turn in 0..TURNS {
                store.rename(&id, &format!("Doorbell {turn}")).unwrap();
                assert_eq!(store.list().len(), 1);
                turned.send("changes").unwrap();
            }
        });
        let mut had = Vec::new();
        for _ in 0..TURNS * 2 {
            let turn = turns.recv_timeout(Duration::from_secs(20));
            assert!(
                turn.is_ok(),
                "the store's locks waited on each other after {} turns",
                had.len()
            );
            had.extend(turn);
        }
        lines.join().unwrap();
        changes.join().unwrap();
        for thread in ["lines", "changes"] {
            let count = had.iter().filter(|turn| **turn == thread).count();
            assert_eq!(count, TURNS, "{thread}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_slow_log_write_holds_up_no_one_else() {
        let (_folder, store) = store();
        let slow = store.create("Slow", EMPTY).unwrap();
        let other = store.create("Other", EMPTY).unwrap();
        store.hold(&other.id, line("ring"));
        assert_eq!(store.save_held(), []);
        // Writing to a pipe waits until something reads it, as a slow card would.
        let pipe = store.folder_of(&slow.id).join("log.jsonl");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        store.hold(&slow.id, line("one"));
        std::thread::scope(|scope| {
            let saving = scope.spawn(|| store.save_held());
            let file = store.log_file(&slow.id);
            while file.try_lock().is_ok() {
                std::thread::yield_now();
            }
            let others = within(scope, || {
                store.hold(&slow.id, line("two"));
                let added = store.lines_added(&slow.id);
                let lines = store.newest_lines(&other.id, 10).unwrap();
                store.rename(&other.id, "Renamed").unwrap();
                (added, texts(&lines).join(" "))
            });
            // The write ends before anything is checked, so a test that fails doesn't hang.
            let mut reading = fs::File::open(&pipe).unwrap();
            std::io::Read::read_to_end(&mut reading, &mut Vec::new()).unwrap();
            assert_eq!(
                others,
                Some((2, "ring".into())),
                "they waited for the write"
            );
            // A pipe can't be synced, so the write fails, and its line is dropped.
            let failed = saving.join().unwrap();
            assert_eq!(failed.len(), 1);
            assert_eq!(failed[0].0, slow.id);
        });
        fs::remove_file(&pipe).unwrap();
        assert_eq!(texts(&store.newest_lines(&slow.id, 10).unwrap()), ["two"]);
    }

    #[test]
    fn a_log_read_while_lines_are_saved_has_each_line_once() {
        let (_folder, store) = store();
        let id = store.create("Counter", EMPTY).unwrap().id;
        std::thread::scope(|scope| {
            let writing = scope.spawn(|| {
                for number in 0..300 {
                    store.hold(&id, line(&number.to_string()));
                    if number % 7 == 0 {
                        assert_eq!(store.save_held(), []);
                    }
                }
                assert_eq!(store.save_held(), []);
            });
            while !writing.is_finished() {
                let lines = store.newest_lines(&id, 1000).unwrap();
                let numbers: Vec<usize> = lines.iter().map(|l| l.text.parse().unwrap()).collect();
                assert_eq!(numbers, (0..numbers.len()).collect::<Vec<_>>());
            }
            writing.join().unwrap();
        });
        assert_eq!(store.newest_lines(&id, 1000).unwrap().len(), 300);
        assert!(store.unsaved().held.is_empty());
    }

    #[test]
    fn pages_hear_of_each_change_they_would_see() {
        let (_folder, store) = store();
        let mut changes = store.changes();
        let mut heard = || {
            let changed = changes.has_changed().unwrap();
            changes.mark_unchanged();
            changed
        };
        assert!(!heard());
        let id = store.create("Alarm", EMPTY).unwrap().id;
        assert!(heard(), "made");
        store.rename(&id, "Bell").unwrap();
        assert!(heard(), "renamed");
        // A line in its log is for its own pages, which wait for it apart.
        let mut lines = store.log_changes(&id);
        let other = store.create("Other", EMPTY).unwrap().id;
        assert!(heard(), "another made");
        let other_lines = store.log_changes(&other);
        store.hold(&id, line("ring"));
        assert!(!heard(), "a log line isn't a change to the list");
        assert!(lines.has_changed().unwrap(), "a log line");
        assert!(!other_lines.has_changed().unwrap());
        lines.mark_unchanged();
        store.hold(&other, line("ring"));
        assert!(other_lines.has_changed().unwrap());
        assert!(!lines.has_changed().unwrap());
        // Whoever stops waiting is forgotten, and a line for a log nobody waits on is still kept.
        drop((lines, other_lines));
        let again = store.log_changes(&other);
        assert_eq!(lock(&store.log_changes).len(), 1);
        store.hold(&id, line("again"));
        assert_eq!(store.lines_added(&id), 2);
        drop(again);
        assert_eq!(store.save_held(), []);
        assert!(!store.get(&id).unwrap().name.is_empty());
        assert!(
            !heard(),
            "saving lines and reading change nothing pages see"
        );
        store.delete(&id).unwrap();
        assert!(heard(), "deleted");
    }

    #[test]
    fn lines_waiting_to_be_saved_are_in_the_log_at_once() {
        let (_folder, store) = store();
        let made = store.create("Doorbell", EMPTY).unwrap();
        let other = store.create("Alarm", EMPTY).unwrap();
        assert_eq!(store.lines_added(&made.id), 0);
        store.hold(&made.id, line("one"));
        store.hold(&made.id, line("two"));
        store.hold(&other.id, line("ring"));
        assert_eq!(store.lines_added(&made.id), 2);
        assert_eq!(
            texts(&store.newest_lines(&made.id, 10).unwrap()),
            ["one", "two"]
        );
        assert!(store.log(&made.id).unwrap().newest(10).unwrap().is_empty());
        assert_eq!(store.save_held(), []);
        assert_eq!(
            texts(&store.log(&made.id).unwrap().newest(10).unwrap()),
            ["one", "two"]
        );
        store.hold(&made.id, line("three"));
        assert_eq!(
            texts(&store.newest_lines(&made.id, 2).unwrap()),
            ["two", "three"]
        );
        assert_eq!(store.lines_added(&made.id), 3);
        assert_eq!(texts(&store.newest_lines(&other.id, 10).unwrap()), ["ring"]);
        assert_eq!(store.lines_added(&other.id), 1);
    }

    #[test]
    fn lines_for_a_project_that_is_gone_are_dropped() {
        let (_folder, store) = store();
        let made = store.create("Doorbell", EMPTY).unwrap();
        store.hold(&made.id, line("one"));
        store.delete(&made.id).unwrap();
        assert_eq!(store.save_held(), []);
        assert_eq!(
            store.newest_lines(&made.id, 10),
            Err(StoreError::ProjectMissing.into())
        );
        let broken = store.create("Broken", EMPTY).unwrap();
        fs::create_dir_all(store.folder_of(&broken.id).join("log.jsonl")).unwrap();
        store.hold(&broken.id, line("lost"));
        let failed = store.save_held();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0, broken.id);
        assert!(store.newest_lines(&broken.id, 10).is_err());
    }

    #[test]
    fn a_line_written_at_once_is_counted_and_its_pages_hear_of_it() {
        let (_folder, store) = store();
        let id = store.create("Doorbell", EMPTY).unwrap().id;
        let other = store.create("Alarm", EMPTY).unwrap().id;
        let mut lines = store.log_changes(&id);
        let other_lines = store.log_changes(&other);
        store.write_line(&id, line("ring")).unwrap();
        assert_eq!(store.lines_added(&id), 1);
        assert_eq!(store.lines_added(&other), 0);
        assert!(lines.has_changed().unwrap(), "a log line");
        assert!(
            !other_lines.has_changed().unwrap(),
            "another project's line"
        );
        lines.mark_unchanged();
        store.hold(&id, line("held"));
        store.write_line(&id, line("again")).unwrap();
        assert_eq!(store.lines_added(&id), 3);
        assert!(lines.has_changed().unwrap());
    }

    #[test]
    fn a_line_written_at_once_is_in_the_log_once_with_the_held_ones() {
        let (_folder, store) = store();
        let id = store.create("Doorbell", EMPTY).unwrap().id;
        store.hold(&id, line("one"));
        store.write_line(&id, line("two")).unwrap();
        store.hold(&id, line("three"));
        // Lines in the file come first, then the ones still held, as they will be saved.
        assert_eq!(
            texts(&store.newest_lines(&id, 10).unwrap()),
            ["two", "one", "three"]
        );
        assert_eq!(texts(&store.log(&id).unwrap().newest(10).unwrap()), ["two"]);
        assert_eq!(store.save_held(), []);
        assert_eq!(
            texts(&store.newest_lines(&id, 10).unwrap()),
            ["two", "one", "three"]
        );
    }

    #[test]
    fn lines_written_at_once_and_held_lines_saved_at_the_same_time_keep_the_older_log() {
        const ROUNDS: usize = 10;
        let (_folder, store) = store();
        let id = store.create("Doorbell", EMPTY).unwrap().id;
        let folder = store.folder_of(&id);
        let (old, newest) = (folder.join("log.old.jsonl"), folder.join("log.jsonl"));
        // One line that fills the log to its limit, so the next line moves the file aside.
        let mut full = b"\n".to_vec();
        serde_json::to_writer(
            &mut full,
            &line(&"x".repeat(usize::try_from(MOST_BYTES).unwrap())),
        )
        .unwrap();
        full.push(b'\n');
        for round in 0..ROUNDS {
            fs::write(&newest, &full).unwrap();
            let (written, held) = (format!("written {round}"), format!("held {round}"));
            store.hold(&id, line(&held));
            let both = std::sync::Barrier::new(2);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    both.wait();
                    store.write_line(&id, line(&written)).unwrap();
                });
                both.wait();
                assert_eq!(store.save_held(), []);
            });
            let mut found = store.newest_lines(&id, 2).unwrap();
            found.sort_by(|a, b| a.text.cmp(&b.text));
            assert_eq!(texts(&found), [&held, &written], "round {round}");
            assert!(
                fs::read(&old).unwrap() == full,
                "round {round}: the older log"
            );
        }
    }

    #[test]
    fn a_line_for_a_project_that_is_gone_is_refused_and_makes_no_file() {
        let (_folder, store) = store();
        assert_eq!(
            store.write_line(&nobody(), line("lost")),
            Err(StoreError::ProjectMissing.into())
        );
        assert!(!store.folder_of(&nobody()).exists());
        let id = store.create("Doorbell", EMPTY).unwrap().id;
        store.delete(&id).unwrap();
        assert_eq!(
            store.write_line(&id, line("lost")),
            Err(StoreError::ProjectMissing.into())
        );
        assert!(!store.folder_of(&id).exists());
        let in_trash = store
            .trash()
            .join(names_in(&store.trash()).unwrap().remove(0));
        assert!(!in_trash.join("log.jsonl").exists());
        assert_eq!(store.lines_added(&id), 0);
    }

    #[test]
    fn a_project_is_the_same_after_a_restart() {
        let (folder, store) = store();
        let made = store.create("Motion alarm", r#"{"blocks": [1]}"#).unwrap();
        assert_eq!(store.save(&made.id, 1, r#"{"blocks": [2]}"#), Ok(2));
        store.set_start_with_pi(&made.id, true).unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(again.list(), store.list());
        let project = again.get(&made.id).unwrap();
        assert_eq!(project.workspace.get(), r#"{"blocks": [2]}"#);
        assert_eq!((project.revision, project.start_with_pi), (2, true));
        assert!(again.problems().is_empty());
    }

    #[test]
    fn a_copy_has_the_same_blocks_and_nothing_else_of_the_project() {
        let (_folder, store) = store();
        let blocks = r#"{"blocks": [1], "variables": [{"id": "n"}], "zonk_tunes": [], "zonk_functions": []}"#;
        let made = store.create("Alarm", blocks).unwrap();
        store.mark_run(&made).unwrap();
        store.set_start_with_pi(&made.id, true).unwrap();
        store.hold(&made.id, line("ran"));
        assert!(store.save_held().is_empty());
        let before = store.get(&made.id).unwrap();
        let copy = store.duplicate(&made.id, "Alarm copy").unwrap();
        assert_ne!(copy.id, made.id);
        assert_eq!(copy.workspace.get(), blocks, "kept exactly");
        assert_eq!((copy.name.as_str(), copy.revision), ("Alarm copy", 1));
        assert_eq!((copy.start_with_pi, copy.last_run), (false, None));
        assert!(store.checkpoints(&copy.id).unwrap().is_empty());
        assert!(store.newest_lines(&copy.id, 10).unwrap().is_empty());
        // The project it came from is as it was, with its checkpoint, its log and its switch.
        let after = store.get(&made.id).unwrap();
        assert_eq!(after.summary(), before.summary());
        assert_eq!(after.workspace.get(), before.workspace.get());
        assert_eq!(store.checkpoints(&made.id).unwrap().len(), 1);
        assert_eq!(texts(&store.newest_lines(&made.id, 10).unwrap()), ["ran"]);
        let list = store.list();
        let mut listed = names(&list);
        listed.sort_unstable();
        assert_eq!(listed, ["Alarm", "Alarm copy"]);
        // The copy is a project like any other after a restart.
        let again = Store::open(store.projects().parent().unwrap()).unwrap();
        assert_eq!(again.get(&copy.id).unwrap().workspace.get(), blocks);
    }

    #[test]
    fn a_copy_with_a_taken_name_gets_a_number_and_a_bad_copy_is_refused() {
        let (_folder, store) = store();
        let made = store.create("Alarm", "{}").unwrap();
        assert_eq!(store.duplicate(&made.id, "alarm").unwrap().name, "alarm 2");
        assert_eq!(
            store.duplicate(&made.id, "  ").map(drop),
            Err(StoreError::BadName {
                most: crate::project::LONGEST_NAME
            }
            .into())
        );
        assert_eq!(
            store.duplicate(&nobody(), "Copy").map(drop),
            Err(StoreError::ProjectMissing.into())
        );
        assert_eq!(store.list().len(), 2, "nothing was made by the two refused");
        // A project from a newer Zonk isn't copied: the copy would lose what was added to it.
        make_newer(&store.folder_of(&made.id));
        assert_eq!(
            store.duplicate(&made.id, "Copy").map(drop),
            Err(StoreError::ProjectNewer { format: 3 }.into())
        );
    }

    #[test]
    fn a_full_pi_takes_no_copy() {
        let (_folder, store) = store();
        let first = store.create("Project 0", "{}").unwrap();
        for number in 1..MOST_PROJECTS {
            store.create(&format!("Project {number}"), "{}").unwrap();
        }
        assert_eq!(
            store.duplicate(&first.id, "One more").map(drop),
            Err(StoreError::TooManyProjects {
                most: MOST_PROJECTS
            }
            .into())
        );
        assert_eq!(store.list().len(), MOST_PROJECTS);
    }

    #[test]
    fn names_are_unique_ignoring_capitals() {
        let (_folder, store) = store();
        let first = store.create("Alarm", EMPTY).unwrap();
        let second = store.create("ALARM", EMPTY).unwrap();
        assert_eq!(second.name, "ALARM 2");
        let long = "x".repeat(40);
        store.create(&long, EMPTY).unwrap();
        let cut = store.create(&long, EMPTY).unwrap();
        assert_eq!(cut.name, format!("{} 2", "x".repeat(38)));
        let taken = store.rename(&second.id, " alarm");
        assert_eq!(
            taken,
            Err(StoreError::NameTaken {
                name: "alarm".into()
            }
            .into())
        );
        store.rename(&first.id, "alarm").unwrap();
        assert!(names(&store.list()).contains(&"alarm"));
        assert!(store.rename(&first.id, "  ").is_err());
    }

    #[test]
    fn an_edit_from_an_old_copy_is_kept_as_a_checkpoint() {
        let (_folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        assert_eq!(store.save(&id, 1, r#"{"page":1}"#), Ok(2));
        let late = store.save(&id, 1, r#"{"page":2}"#);
        assert_eq!(late, Err(StoreError::ProjectChanged.into()));
        assert_eq!(store.get(&id).unwrap().workspace.get(), r#"{"page":1}"#);
        let checkpoints = store.checkpoints(&id).unwrap();
        assert_eq!(checkpoints[0].kind, Kind::OtherPage);
        let back = store.go_back(&id, checkpoints[0].number).unwrap();
        assert_eq!((back.workspace.get(), back.revision), (r#"{"page":2}"#, 3));
    }

    #[test]
    fn sending_the_same_blocks_again_changes_nothing() {
        let (_folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        assert_eq!(store.save(&id, 1, r#"{"a":1}"#), Ok(2));
        // The answer was lost, so the page sends it again.
        assert_eq!(store.save(&id, 1, r#"{"a":1}"#), Ok(2));
        assert!(store.checkpoints(&id).unwrap().is_empty());
    }

    #[test]
    fn blocks_from_a_page_that_lost_its_turn_are_kept_aside_once() {
        let (_folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.keep_aside(&id, r#"{"v":1}"#).unwrap();
        assert!(store.checkpoints(&id).unwrap().is_empty());
        store.keep_aside(&id, r#"{"v":2}"#).unwrap();
        assert_eq!(store.checkpoints(&id).unwrap()[0].kind, Kind::OtherPage);
        assert_eq!(store.get(&id).unwrap().revision, 1);
    }

    #[test]
    fn going_back_can_be_undone() {
        let (_folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        let first = store
            .checkpoint(&id, Kind::Asked, Some(" works great "))
            .unwrap();
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        assert_eq!(
            store.go_back(&id, first).unwrap().workspace.get(),
            r#"{"v":1}"#
        );
        let all = store.checkpoints(&id).unwrap();
        assert_eq!(all[1].name.as_deref(), Some("works great"));
        assert_eq!(all[0].kind, Kind::Before);
        let undone = store.go_back(&id, all[0].number).unwrap();
        assert_eq!(undone.workspace.get(), r#"{"v":2}"#);
        assert_eq!(
            store.go_back(&id, 99).err(),
            Some(StoreError::CheckpointMissing.into())
        );
    }

    #[test]
    fn a_checkpoint_is_made_while_working_for_a_long_time() {
        let (_folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        store.save(&id, 1, r#"{"v":1}"#).unwrap();
        assert!(store.checkpoints(&id).unwrap().is_empty());
        let long_ago = Instant::now().checked_sub(CHECKPOINT_EVERY).unwrap();
        store.known().copied.insert(id.clone(), long_ago);
        store.save(&id, 2, r#"{"v":2}"#).unwrap();
        store.save(&id, 3, r#"{"v":3}"#).unwrap();
        let all = store.checkpoints(&id).unwrap();
        assert_eq!((all.len(), all[0].kind), (1, Kind::Time));
    }

    #[test]
    fn running_remembers_the_version_that_ran() {
        let (_folder, store) = store();
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let id = project.id.clone();
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        let ran = store.mark_run(&project).unwrap();
        assert_eq!(store.mark_run(&project), Ok(ran));
        assert_eq!(store.checkpoints(&id).unwrap().len(), 1);
        assert_eq!(store.get(&id).unwrap().workspace.get(), r#"{"v":2}"#);
        assert_eq!(store.get(&id).unwrap().last_run, Some(ran));
        assert_eq!(store.summary(&id).unwrap().last_run, Some(ran));
        assert_eq!(
            store.go_back(&id, ran).unwrap().workspace.get(),
            r#"{"v":1}"#
        );
        assert!(store.summary(&nobody()).is_none());
    }

    #[test]
    fn projects_start_in_the_order_they_were_switched_on() {
        let (folder, store) = store();
        let ids = ["A", "B", "C"].map(|name| store.create(name, EMPTY).unwrap().id);
        assert!(store.starting_with_pi().is_empty());
        for id in [&ids[2], &ids[0], &ids[1]] {
            store.set_start_with_pi(id, true).unwrap();
        }
        // Switching on what is on already changes nothing.
        store.set_start_with_pi(&ids[2], true).unwrap();
        assert_eq!(names(&store.starting_with_pi()), ["C", "A", "B"]);
        store.set_start_with_pi(&ids[2], false).unwrap();
        assert_eq!(names(&store.starting_with_pi()), ["A", "B"]);
        store.set_start_with_pi(&ids[2], true).unwrap();
        let store = Store::open(folder.path()).unwrap();
        assert_eq!(names(&store.starting_with_pi()), ["A", "B", "C"]);
        let missing = store.set_start_with_pi(&nobody(), true);
        assert_eq!(missing, Err(StoreError::ProjectMissing.into()));
    }

    #[test]
    fn the_start_order_can_be_changed() {
        let (folder, store) = store();
        let ids = ["A", "B", "C", "D"].map(|name| store.create(name, EMPTY).unwrap().id);
        for id in &ids[..3] {
            store.set_start_with_pi(id, true).unwrap();
        }
        let order = |names: [usize; 3]| names.map(|at| ids[at].clone());
        store.set_start_order(&order([2, 0, 1])).unwrap();
        assert_eq!(names(&store.starting_with_pi()), ["C", "A", "B"]);
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(names(&again.starting_with_pi()), ["C", "A", "B"]);
        // Switched on again, a project goes to the end.
        store.set_start_with_pi(&ids[2], false).unwrap();
        store.set_start_with_pi(&ids[2], true).unwrap();
        assert_eq!(names(&store.starting_with_pi()), ["A", "B", "C"]);
        // The blocks' revision stays, so a page that is open can still save.
        assert_eq!(store.get(&ids[0]).unwrap().revision, 1);
    }

    #[test]
    fn a_start_order_that_fails_partway_is_put_back_as_it_was() {
        let (folder, store) = store();
        let ids = ["A", "B", "C"].map(|name| store.create(name, EMPTY).unwrap().id);
        for id in &ids {
            store.set_start_with_pi(id, true).unwrap();
        }
        // A folder in the way of B's new settings makes its write fail.
        // C and A are written first, so without putting them back C would start first.
        let blocked = store
            .folder_of(&ids[1])
            .join(format!("{SETTINGS_FILE}.new"));
        fs::create_dir(&blocked).unwrap();
        let failed = store.set_start_order(&[ids[2].clone(), ids[0].clone(), ids[1].clone()]);
        let error = failed.unwrap_err();
        assert!(
            matches!(error.downcast_ref(), Some(StoreError::StorageFailed { .. })),
            "{error:?}"
        );
        assert_eq!(names(&store.starting_with_pi()), ["A", "B", "C"]);
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(names(&again.starting_with_pi()), ["A", "B", "C"]);
        // Once the way is clear, the same order can be set.
        fs::remove_dir(&blocked).unwrap();
        store
            .set_start_order(&[ids[2].clone(), ids[0].clone(), ids[1].clone()])
            .unwrap();
        assert_eq!(names(&store.starting_with_pi()), ["C", "A", "B"]);
    }

    #[test]
    fn projects_with_the_same_start_place_go_by_their_ids() {
        let (folder, store) = store();
        let ids = ["A", "B", "C"].map(|name| store.create(name, EMPTY).unwrap().id);
        for id in &ids {
            store.set_start_with_pi(id, true).unwrap();
            let mut project = store.read(id).unwrap();
            project.start_place = 1;
            let mut known = store.known();
            store
                .write(&mut known, &mut project, Part::Settings)
                .unwrap();
        }
        let mut by_id = ids.to_vec();
        by_id.sort();
        let starting = |store: &Store| -> Vec<ProjectId> {
            store
                .starting_with_pi()
                .into_iter()
                .map(|project| project.id)
                .collect()
        };
        assert_eq!(starting(&store), by_id);
        assert_eq!(starting(&Store::open(folder.path()).unwrap()), by_id);
    }

    #[test]
    fn a_start_order_must_name_each_starting_project_once() {
        let (_folder, store) = store();
        let ids = ["A", "B", "C"].map(|name| store.create(name, EMPTY).unwrap().id);
        for id in &ids[..2] {
            store.set_start_with_pi(id, true).unwrap();
        }
        let wrong = [
            vec![ids[0].clone()],
            vec![ids[0].clone(), ids[0].clone()],
            vec![ids[0].clone(), ids[2].clone()],
            vec![ids[1].clone(), ids[0].clone(), ids[2].clone()],
            vec![ids[1].clone(), ids[0].clone(), nobody()],
        ];
        for order in wrong {
            assert_eq!(
                store.set_start_order(&order),
                Err(StoreError::StartsChanged.into())
            );
        }
        assert_eq!(names(&store.starting_with_pi()), ["A", "B"]);
        assert_eq!(
            store.set_start_order(&[]),
            Err(StoreError::StartsChanged.into())
        );
    }

    #[test]
    fn the_version_to_start_is_the_one_that_last_ran() {
        let (_folder, store) = store();
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let id = &project.id;
        assert_eq!(store.last_run(id).err(), Some(StoreError::NeverRun.into()));
        let ran = store.mark_run(&project).unwrap();
        store.save(id, 1, r#"{"v":2}"#).unwrap();
        assert_eq!(store.last_run(id).unwrap().workspace.get(), r#"{"v":1}"#);
        assert_eq!(
            store.last_run(&nobody()).err(),
            Some(StoreError::ProjectMissing.into())
        );
        let copy = store.checkpoints_of(id).path(ran).unwrap();
        fs::write(&copy, "{").unwrap();
        // A damaged or missing version gives the advice that helps: press ZONK! again.
        assert_eq!(store.last_run(id).err(), Some(StoreError::NeverRun.into()));
        fs::remove_file(&copy).unwrap();
        assert_eq!(store.last_run(id).err(), Some(StoreError::NeverRun.into()));
        // Going back to it is still refused as a checkpoint that isn't there.
        assert_eq!(
            store.go_back(id, ran).err(),
            Some(StoreError::CheckpointMissing.into())
        );
    }

    #[test]
    fn a_full_card_points_at_the_deleted_projects_not_at_deleting_one() {
        let full = StoreError::StorageFull {
            what: "a project".into(),
            cause: std::io::Error::from(std::io::ErrorKind::StorageFull),
        };
        let message = zonk_errors::Problem::message(&full);
        assert!(message.contains("empty the deleted projects"), "{message}");
        assert!(!message.contains("delete a project"), "{message}");
    }

    #[test]
    fn a_deleted_project_can_come_back() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.set_start_with_pi(&id, true).unwrap();
        store.delete(&id).unwrap();
        assert_eq!(
            store.get(&id).err(),
            Some(StoreError::ProjectMissing.into())
        );
        assert_eq!(store.delete(&id), Err(StoreError::ProjectMissing.into()));
        assert!(store.log(&id).is_err());
        store.create("Alarm", EMPTY).unwrap();
        let store = Store::open(folder.path()).unwrap();
        assert_eq!(names(&store.deleted().unwrap()), ["Alarm"]);
        let back = store.undelete(&id).unwrap();
        assert_eq!((back.name.as_str(), back.start_with_pi), ("Alarm 2", false));
        assert_eq!(store.get(&id).unwrap().workspace.get(), r#"{"v":1}"#);
        assert_eq!(store.undelete(&id), Err(StoreError::ProjectMissing.into()));
    }

    /// A project that starts with the Pi, deleted, with another project now called by its name.
    fn deleted_alarm(store: &Store) -> ProjectId {
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.set_start_with_pi(&id, true).unwrap();
        store.delete(&id).unwrap();
        store.create("Alarm", EMPTY).unwrap();
        id
    }

    /// Checks that a project is in the trash under this name and not listed, in this store and in
    /// one opened again, and that nothing starts with the Pi.
    fn still_in_the_trash(folder: &Path, store: &Store, id: &ProjectId, name: &str) {
        for store in [store, &Store::open(folder).unwrap()] {
            assert_eq!(names(&store.deleted().unwrap()), [name]);
            assert!(store.list().iter().all(|project| project.id != *id));
            assert!(store.starting_with_pi().is_empty());
        }
    }

    #[test]
    fn a_project_whose_settings_cant_be_written_stays_in_the_trash() {
        let (folder, store) = store();
        let id = deleted_alarm(&store);
        let in_trash = store.trash().join(store.name_in_trash(&id).unwrap());
        let in_the_way = in_trash.join(format!("{SETTINGS_FILE}.new"));
        fs::create_dir(&in_the_way).unwrap();
        assert!(store.undelete(&id).is_err());
        still_in_the_trash(folder.path(), &store, &id, "Alarm");
        fs::remove_dir(&in_the_way).unwrap();
        let back = store.undelete(&id).unwrap();
        assert_eq!((back.name.as_str(), back.start_with_pi), ("Alarm 2", false));
    }

    #[test]
    fn a_project_whose_folder_cant_be_moved_stays_in_the_trash() {
        let (folder, store) = store();
        let id = deleted_alarm(&store);
        // A folder with something in it is in the way on every system.
        let in_the_way = store.folder_of(&id);
        fs::create_dir(&in_the_way).unwrap();
        fs::write(in_the_way.join("other"), "something").unwrap();
        assert!(store.undelete(&id).is_err());
        // Its new settings were written in the trash, where they are safe: switched off, and a
        // name that is free.
        still_in_the_trash(folder.path(), &store, &id, "Alarm 2");
        fs::remove_dir_all(&in_the_way).unwrap();
        assert_eq!(store.undelete(&id).unwrap().name, "Alarm 2");
    }

    #[test]
    fn a_project_out_of_the_trash_stays_switched_off_and_renamed_after_a_restart() {
        let (folder, store) = store();
        let id = deleted_alarm(&store);
        store.undelete(&id).unwrap();
        let again = Store::open(folder.path()).unwrap();
        let back = again.summary(&id).unwrap();
        assert_eq!((back.name.as_str(), back.start_with_pi), ("Alarm 2", false));
        assert!(again.starting_with_pi().is_empty());
    }

    #[test]
    fn the_trash_keeps_the_last_twenty() {
        let (_folder, store) = store();
        let ids: Vec<ProjectId> = (0..22)
            .map(|_| store.create("Alarm", EMPTY).unwrap().id)
            .collect();
        for id in &ids {
            store.delete(id).unwrap();
        }
        let left = store.deleted().unwrap();
        assert_eq!(left.len(), 20);
        assert_eq!(left[0].id, ids[21]);
        assert_eq!(left[19].id, ids[2]);
    }

    /// Runs `look` on another thread while this one holds the lock that changes take, as a
    /// change waiting on a slow card does. Gives back what it saw, and whether it had to wait.
    fn while_changing<T: Send>(store: &Store, look: impl FnOnce(&Store) -> T + Send) -> (T, bool) {
        std::thread::scope(|scope| {
            let changing = store.known();
            let looking = scope.spawn(|| look(store));
            let until = Instant::now() + Duration::from_secs(2);
            while !looking.is_finished() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            let waited = !looking.is_finished();
            drop(changing);
            (looking.join().unwrap(), waited)
        })
    }

    #[test]
    fn projects_can_be_looked_at_while_a_change_is_written() {
        let (_folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        let (summary, waited) = while_changing(&store, |store| store.summary(&id));
        assert!(!waited, "looking waited for the change");
        assert_eq!(summary.unwrap().name, "Alarm");
        let (all, waited) = while_changing(&store, Store::list);
        assert!(!waited, "listing waited for the change");
        assert_eq!(names(&all), ["Alarm"]);
    }

    #[test]
    fn what_can_be_looked_at_follows_every_change() {
        let (folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        store.rename(&id, "Doorbell").unwrap();
        assert_eq!(store.summary(&id).unwrap().name, "Doorbell");
        let other = store.create("Lamp", EMPTY).unwrap().id;
        store.delete(&other).unwrap();
        assert_eq!(store.summary(&other), None);
        assert_eq!(names(&store.list()), ["Doorbell"]);
        store.undelete(&other).unwrap();
        let sorted = |list: Vec<Summary>| {
            let mut all: Vec<String> = list.into_iter().map(|summary| summary.name).collect();
            all.sort();
            all
        };
        assert_eq!(sorted(store.list()), ["Doorbell", "Lamp"]);
        let reopened = Store::open(folder.path()).unwrap();
        assert_eq!(sorted(reopened.list()), ["Doorbell", "Lamp"]);
    }

    /// Deletes a new project, changes its file in the trash, and tries to bring it back.
    fn undelete_changed(
        change: impl Fn(&str, &str) -> String,
    ) -> (tempfile::TempDir, Store, Result<Summary, ZonkError>) {
        let (folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        store.delete(&id).unwrap();
        let file = store
            .trash()
            .join(format!("00000001-{id}"))
            .join(SETTINGS_FILE);
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, change(&text, id.as_str())).unwrap();
        let undeleted = store.undelete(&id);
        (folder, store, undeleted)
    }

    #[test]
    fn a_trashed_project_with_another_id_stays_in_the_trash() {
        let (_folder, store, undeleted) =
            undelete_changed(|text, id| text.replace(id, nobody().as_str()));
        assert!(matches!(
            undeleted
                .as_ref()
                .map_err(ZonkError::downcast_ref::<ProjectError>),
            Err(Some(ProjectError::Unreadable { .. }))
        ));
        assert_eq!(store.deleted().unwrap().len(), 1);
        assert!(store.list().is_empty());
    }

    #[test]
    fn a_damaged_project_in_the_trash_is_left_out_and_noted() {
        let (_folder, store, undeleted) = undelete_changed(|_, _| "{".into());
        assert!(matches!(
            undeleted
                .as_ref()
                .map_err(ZonkError::downcast_ref::<ProjectError>),
            Err(Some(ProjectError::Unreadable { .. }))
        ));
        let (deleted, notes) = logged(|| store.deleted().unwrap());
        assert!(deleted.is_empty());
        assert!(notes.contains("a deleted project was left out"), "{notes}");
        assert!(notes.contains("project_unreadable"), "{notes}");
    }

    #[test]
    fn a_trashed_project_from_a_newer_zonk_stays_in_the_trash_as_it_is() {
        let newer = |text: &str, _: &str| text.replace("\"format\":2", "\"format\":3,\"new\":true");
        let (_folder, store, undeleted) = undelete_changed(newer);
        assert_eq!(
            undeleted,
            Err(StoreError::TrashedProjectNewer { format: 3 }.into())
        );
        assert!(store.list().is_empty());
        let trash = store.trash().join(
            fs::read_dir(store.trash())
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .file_name(),
        );
        let kept = fs::read_to_string(trash.join(SETTINGS_FILE)).unwrap();
        assert!(kept.contains("\"new\":true"));
    }

    #[test]
    fn there_is_a_most_projects() {
        let (_folder, store) = store();
        let summary = store.create("Alarm", EMPTY).unwrap().summary();
        for number in 1..MOST_PROJECTS {
            let mut known = store.known();
            known.projects.insert(id_of(number), summary.clone());
        }
        let full = ZonkError::from(StoreError::TooManyProjects { most: 200 });
        assert_eq!(store.create("One more", EMPTY).err(), Some(full.clone()));
        assert_eq!(store.undelete(&nobody()), Err(full));
    }

    #[test]
    fn a_damaged_project_comes_back_from_its_newest_checkpoint() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.checkpoint(&id, Kind::Asked, None).unwrap();
        let lost = store.create("Lost", EMPTY).unwrap().id;
        for id in [&id, &lost] {
            fs::write(store.folder_of(id).join(SETTINGS_FILE), "{\"form").unwrap();
        }
        let store = Store::open(folder.path()).unwrap();
        assert_eq!(names(&store.list()), ["Alarm"]);
        assert_eq!(store.get(&id).unwrap().workspace.get(), r#"{"v":1}"#);
        let problems = store.problems();
        let [problem] = &problems[..] else {
            panic!("{problems:?}");
        };
        assert!(matches!(
            problem.downcast_ref(),
            Some(ProjectError::Unreadable { .. })
        ));
    }

    #[test]
    fn a_project_whose_file_is_gone_comes_back_from_its_newest_checkpoint() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.checkpoint(&id, Kind::Asked, None).unwrap();
        fs::remove_file(store.folder_of(&id).join(SETTINGS_FILE)).unwrap();
        let store = Store::open(folder.path()).unwrap();
        assert_eq!(store.get(&id).unwrap().workspace.get(), r#"{"v":1}"#);
        assert!(store.problems().is_empty());
    }

    #[test]
    fn a_project_that_cant_be_read_for_now_is_left_as_it_is() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.checkpoint(&id, Kind::Asked, None).unwrap();
        store.set_start_with_pi(&id, true).unwrap();
        let file = store.folder_of(&id).join(SETTINGS_FILE);
        let text = fs::read_to_string(&file).unwrap();
        // A folder in its place can't be read, like a card that fails for a moment.
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let opened = Store::open(folder.path()).unwrap();
        assert!(opened.list().is_empty());
        assert!(matches!(
            opened.problems()[..],
            [ref error] if matches!(error.downcast_ref(), Some(StoreError::StorageFailed { .. }))
        ));
        assert!(!store.folder_of(&id).join("settings.damaged.json").exists());
        // When the card reads again, the project is as it was, and still starts with the Pi.
        fs::remove_dir(&file).unwrap();
        fs::write(&file, text).unwrap();
        let opened = Store::open(folder.path()).unwrap();
        assert!(opened.get(&id).unwrap().start_with_pi);
    }

    #[test]
    fn a_damaged_file_that_cant_be_put_aside_is_not_written_over() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.checkpoint(&id, Kind::Asked, None).unwrap();
        let file = store.folder_of(&id).join(SETTINGS_FILE);
        fs::write(&file, "{\"form").unwrap();
        // A folder that isn't empty can't be replaced by the damaged file.
        let aside = store.folder_of(&id).join("settings.damaged.json");
        fs::create_dir(&aside).unwrap();
        fs::write(aside.join("x"), "").unwrap();
        let opened = Store::open(folder.path()).unwrap();
        assert!(opened.list().is_empty());
        assert!(matches!(
            opened.problems()[..],
            [ref error] if matches!(error.downcast_ref(), Some(StoreError::StorageFailed { .. }))
        ));
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"form");
    }

    #[test]
    fn a_folder_with_another_projects_file_is_not_used() {
        let (folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        let copy = store.folder_of(&nobody());
        fs::create_dir(&copy).unwrap();
        for file in [SETTINGS_FILE, BLOCKS_FILE] {
            fs::copy(store.folder_of(&id).join(file), copy.join(file)).unwrap();
        }
        assert_eq!(Store::open(folder.path()).unwrap().list().len(), 1);
    }

    #[test]
    fn a_folder_not_named_for_a_project_is_named_as_a_problem() {
        let (folder, store) = store();
        store.create("Alarm", EMPTY).unwrap();
        fs::create_dir(store.projects().join("copy")).unwrap();
        let store = Store::open(folder.path()).unwrap();
        assert_eq!(store.list().len(), 1);
        let problems = store.problems();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].to_string().contains("copy"), "{}", problems[0]);
    }

    #[test]
    fn a_project_from_a_newer_zonk_can_only_be_looked_at() {
        let (folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        make_newer(&store.folder_of(&id));
        let store = Store::open(folder.path()).unwrap();
        assert!(store.list()[0].read_only);
        assert!(store.get(&id).is_ok());
        let newer = Err(StoreError::ProjectNewer { format: 3 }.into());
        assert_eq!(store.save(&id, 1, r#"{"v":2}"#), newer);
        assert_eq!(
            store.rename(&id, "Other"),
            Err(StoreError::ProjectNewer { format: 3 }.into())
        );
        // Neither file was written over.
        let settings = fs::read_to_string(store.folder_of(&id).join(SETTINGS_FILE)).unwrap();
        assert!(settings.contains("\"new\":true"), "{settings}");
    }

    #[test]
    fn room_is_made_by_removing_old_checkpoints() {
        let (_folder, store) = store();
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let id = project.id.clone();
        store.mark_run(&project).unwrap();
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        store.checkpoint(&id, Kind::Time, None).unwrap();
        let known = store.known();
        assert_eq!(store.make_room(&known, &project), Ok(true));
        assert_eq!(store.make_room(&known, &project), Ok(false));
        drop(known);
        assert_eq!(store.checkpoints(&id).unwrap()[0].kind, Kind::Run);
    }

    #[test]
    fn a_full_card_keeps_the_run_being_marked_and_the_one_before() {
        let (_folder, store) = store();
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let id = project.id.clone();
        assert_eq!(store.mark_run(&project), Ok(1));
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        fill_card(1);
        let marked = store.mark_run(&store.get(&id).unwrap());
        assert!(is_full(&marked), "{marked:?}");
        assert_eq!(numbers(&store, &id), [2, 1]);
        assert_eq!(store.last_run(&id).unwrap().workspace.get(), r#"{"v":1}"#);
        assert_eq!(store.summary(&id).unwrap().last_run, Some(1));
    }

    #[test]
    fn a_full_card_keeps_the_first_run_being_marked() {
        let (_folder, store) = store();
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let id = project.id.clone();
        fill_card(1);
        let marked = store.mark_run(&project);
        assert!(is_full(&marked), "{marked:?}");
        assert_eq!(numbers(&store, &id), [1]);
        assert_eq!(store.last_run(&id).err(), Some(StoreError::NeverRun.into()));
    }

    #[test]
    fn a_full_card_keeps_a_checkpoint_a_run_reuses() {
        let (_folder, store) = store();
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let id = project.id.clone();
        assert_eq!(store.mark_run(&project), Ok(1));
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        assert_eq!(store.checkpoint(&id, Kind::Time, None), Ok(2));
        fill_card(1);
        let marked = store.mark_run(&store.get(&id).unwrap());
        assert!(is_full(&marked), "{marked:?}");
        assert_eq!(numbers(&store, &id), [2, 1]);
        assert_eq!(store.last_run(&id).unwrap().workspace.get(), r#"{"v":1}"#);
    }

    #[test]
    fn a_full_card_makes_room_from_other_checkpoints_to_mark_a_run() {
        let (_folder, store) = store();
        let other = store.create("Other", r#"{"v":0}"#).unwrap();
        assert_eq!(store.checkpoint(&other.id, Kind::Time, None), Ok(1));
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let id = project.id.clone();
        assert_eq!(store.mark_run(&project), Ok(1));
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        fill_card(1);
        assert_eq!(store.mark_run(&store.get(&id).unwrap()), Ok(2));
        assert!(numbers(&store, &other.id).is_empty());
        assert_eq!(numbers(&store, &id), [2, 1]);
        assert_eq!(store.last_run(&id).unwrap().workspace.get(), r#"{"v":2}"#);
    }

    #[test]
    fn each_project_has_its_own_log() {
        let (_folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        assert!(store.log(&id).unwrap().newest(10).unwrap().is_empty());
        assert_eq!(
            store.log(&nobody()).err(),
            Some(StoreError::ProjectMissing.into())
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_change_goes_ahead_while_a_project_is_read_slowly() {
        let (_folder, store) = store();
        let slow = store.create("Slow", EMPTY).unwrap();
        let other = store.create("Other", EMPTY).unwrap();
        let (pipe, text) = slow_file(&store, &slow.id);
        std::thread::scope(|scope| {
            let reading = scope.spawn(|| store.get(&slow.id));
            let mut file = when_read_starts(&pipe);
            let renamed = within(scope, || store.rename(&other.id, "Renamed"));
            file.write_all(text.as_bytes()).unwrap();
            drop(file);
            assert_eq!(renamed, Some(Ok(())), "the change waited for the read");
            assert_eq!(reading.join().unwrap().unwrap().name, "Slow");
        });
        assert_eq!(store.summary(&other.id).unwrap().name, "Renamed");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_project_deleted_while_it_is_read_is_missing() {
        let (_folder, store) = store();
        let project = store.create("Gone", EMPTY).unwrap();
        let (pipe, _) = slow_file(&store, &project.id);
        std::thread::scope(|scope| {
            let reading = scope.spawn(|| store.get(&project.id));
            let mut file = when_read_starts(&pipe);
            let deleted = within(scope, || store.delete(&project.id));
            file.write_all(b"half a project").unwrap();
            drop(file);
            assert_eq!(deleted, Some(Ok(())), "the delete waited for the read");
            assert_eq!(
                reading.join().unwrap().err(),
                Some(StoreError::ProjectMissing.into())
            );
        });
    }

    #[test]
    fn a_project_that_cant_be_read_says_why() {
        let (_folder, store) = store();
        let project = store.create("Broken", EMPTY).unwrap();
        let path = store.folder_of(&project.id).join(SETTINGS_FILE);
        fs::write(&path, "half a project").unwrap();
        let read = store.get(&project.id);
        assert!(
            matches!(
                read.as_ref()
                    .map_err(ZonkError::downcast_ref::<ProjectError>),
                Err(Some(ProjectError::Unreadable { .. }))
            ),
            "{read:?}"
        );
    }

    #[test]
    fn a_setting_is_changed_without_writing_the_blocks() {
        let (folder, store) = store();
        let project = store.create("Alarm", r#"{"v":1}"#).unwrap();
        let other = store.create("Lamp", EMPTY).unwrap();
        let id = &project.id;
        // A folder in the way of the new blocks file: anything that writes the blocks fails.
        let in_the_way = store.folder_of(id).join(format!("{BLOCKS_FILE}.new"));
        fs::create_dir(&in_the_way).unwrap();
        let blocks = || fs::read_to_string(store.folder_of(id).join(BLOCKS_FILE)).unwrap();
        let before = blocks();
        store.rename(id, "Doorbell").unwrap();
        store.set_start_with_pi(&other.id, true).unwrap();
        store.set_start_with_pi(id, true).unwrap();
        store
            .set_start_order(&[id.clone(), other.id.clone()])
            .unwrap();
        assert_eq!(store.mark_run(&project), Ok(1));
        assert_eq!(blocks(), before);
        let saved = store.save(id, 1, r#"{"v":2}"#).unwrap_err();
        assert!(matches!(
            saved.downcast_ref(),
            Some(StoreError::StorageFailed { .. })
        ));
        // Each setting is on the card, and saving the blocks changes none of them.
        fs::remove_dir(&in_the_way).unwrap();
        assert_eq!(store.save(id, 1, r#"{"v":2}"#), Ok(2));
        let settings = fs::read_to_string(store.folder_of(id).join(SETTINGS_FILE)).unwrap();
        let again = Store::open(folder.path()).unwrap();
        let found = again.get(id).unwrap();
        assert_eq!(
            (found.name.as_str(), found.start_with_pi, found.last_run),
            ("Doorbell", true, Some(1))
        );
        assert_eq!((found.revision, found.workspace.get()), (2, r#"{"v":2}"#));
        assert_eq!(names(&again.starting_with_pi()), ["Doorbell", "Lamp"]);
        assert_eq!(
            fs::read_to_string(store.folder_of(id).join(SETTINGS_FILE)).unwrap(),
            settings
        );
    }

    #[test]
    fn saving_blocks_writes_no_settings() {
        let (_folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        let in_the_way = store.folder_of(&id).join(format!("{SETTINGS_FILE}.new"));
        fs::create_dir(&in_the_way).unwrap();
        assert_eq!(store.save(&id, 1, r#"{"v":2}"#), Ok(2));
        let number = store.checkpoint(&id, Kind::Asked, None).unwrap();
        assert_eq!(store.save(&id, 2, r#"{"v":3}"#), Ok(3));
        assert_eq!(store.go_back(&id, number).unwrap().revision, 4);
        assert!(store.rename(&id, "Doorbell").is_err());
        assert_eq!(store.summary(&id).unwrap().name, "Alarm");
    }

    #[test]
    fn a_project_saved_as_one_file_opens_and_is_two_files_after_a_change() {
        let (folder, store) = store();
        let renamed = one_file_project(&store, 1, "Alarm", r#"{"v":1}"#);
        let saved = one_file_project(&store, 2, "Lamp", r#"{"v":2}"#);
        let untouched = one_file_project(&store, 3, "Fan", r#"{"v":3}"#);
        let store = Store::open(folder.path()).unwrap();
        assert!(store.problems().is_empty(), "{:?}", store.problems());
        assert_eq!(store.list().len(), 3);
        let found = store.get(&renamed).unwrap();
        assert_eq!((found.revision, found.workspace.get()), (7, r#"{"v":1}"#));
        assert!(found.start_with_pi && !found.summary().read_only);
        // Looking at it changes nothing on the card.
        assert_eq!(files_of(&store, &renamed), [OLD_FILE]);
        store.rename(&renamed, "Doorbell").unwrap();
        assert_eq!(store.save(&saved, 7, r#"{"v":9}"#), Ok(8));
        for id in [&renamed, &saved] {
            assert_eq!(files_of(&store, id), [BLOCKS_FILE, SETTINGS_FILE]);
        }
        assert_eq!(files_of(&store, &untouched), [OLD_FILE]);
        let again = Store::open(folder.path()).unwrap();
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        let found = again.get(&renamed).unwrap();
        assert_eq!((found.format, found.name.as_str()), (FORMAT, "Doorbell"));
        assert_eq!((found.revision, found.workspace.get()), (7, r#"{"v":1}"#));
        assert!(found.start_with_pi);
        let found = again.get(&saved).unwrap();
        assert_eq!((found.name.as_str(), found.revision), ("Lamp", 8));
        assert_eq!(found.workspace.get(), r#"{"v":9}"#);
        assert_eq!(again.get(&untouched).unwrap().format, 1);
        // A change after that writes only its own part.
        again.rename(&renamed, "Bell").unwrap();
        assert_eq!(files_of(&again, &renamed), [BLOCKS_FILE, SETTINGS_FILE]);
    }

    #[test]
    fn a_one_file_project_in_the_trash_comes_back_as_two_files() {
        let (folder, store) = store();
        let id = one_file_project(&store, 1, "Alarm", r#"{"v":1}"#);
        let store = Store::open(folder.path()).unwrap();
        store.delete(&id).unwrap();
        assert_eq!(names(&store.deleted().unwrap()), ["Alarm"]);
        let back = store.undelete(&id).unwrap();
        assert!(!back.start_with_pi);
        assert_eq!(files_of(&store, &id), [BLOCKS_FILE, SETTINGS_FILE]);
        assert_eq!(store.get(&id).unwrap().workspace.get(), r#"{"v":1}"#);
    }

    #[test]
    fn a_stop_between_the_two_writes_leaves_a_project_that_still_opens() {
        let (folder, store) = store();
        let id = one_file_project(&store, 1, "Alarm", r#"{"v":1}"#);
        let store = Store::open(folder.path()).unwrap();
        // The blocks file is written and then the settings file can't be, as if the Pi lost
        // power between the two.
        let in_the_way = store.folder_of(&id).join(format!("{SETTINGS_FILE}.new"));
        fs::create_dir(&in_the_way).unwrap();
        assert!(store.rename(&id, "Doorbell").is_err());
        assert!(store.save(&id, 7, r#"{"v":2}"#).is_err());
        fs::remove_dir(&in_the_way).unwrap();
        assert_eq!(files_of(&store, &id), [BLOCKS_FILE, OLD_FILE]);
        // It is still the project it was, read from its one file.
        let again = Store::open(folder.path()).unwrap();
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        let found = again.get(&id).unwrap();
        assert_eq!((found.name.as_str(), found.revision), ("Alarm", 7));
        assert_eq!(found.workspace.get(), r#"{"v":1}"#);
        // And the next change goes through, and writes over the blocks file left behind.
        assert_eq!(again.save(&id, 7, r#"{"v":3}"#), Ok(8));
        assert_eq!(files_of(&again, &id), [BLOCKS_FILE, SETTINGS_FILE]);
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(again.get(&id).unwrap().workspace.get(), r#"{"v":3}"#);
    }

    #[test]
    fn a_project_made_only_halfway_is_named_as_a_problem() {
        let (folder, store) = store();
        let id = store.create("Alarm", EMPTY).unwrap().id;
        // Its blocks were written and its settings never were.
        fs::remove_file(store.folder_of(&id).join(SETTINGS_FILE)).unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert!(again.list().is_empty());
        assert!(matches!(
            again.problems()[..],
            [ref error] if matches!(error.downcast_ref(), Some(StoreError::StorageFailed { .. }))
        ));
        assert_eq!(files_of(&again, &id), [BLOCKS_FILE]);
    }

    #[test]
    fn damaged_blocks_come_back_from_a_checkpoint_and_the_settings_are_kept() {
        for damage in [Some("{\"revi"), None] {
            let (folder, store) = store();
            let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
            store.checkpoint(&id, Kind::Asked, None).unwrap();
            store.save(&id, 1, r#"{"v":2}"#).unwrap();
            store.rename(&id, "Doorbell").unwrap();
            store.set_start_with_pi(&id, true).unwrap();
            let file = store.folder_of(&id).join(BLOCKS_FILE);
            match damage {
                Some(text) => fs::write(&file, text).unwrap(),
                None => fs::remove_file(&file).unwrap(),
            }
            let again = Store::open(folder.path()).unwrap();
            assert!(again.problems().is_empty(), "{:?}", again.problems());
            let found = again.get(&id).unwrap();
            assert_eq!(found.workspace.get(), r#"{"v":1}"#);
            assert_eq!(
                (found.name.as_str(), found.start_with_pi),
                ("Doorbell", true)
            );
            let aside = store.folder_of(&id).join("blocks.damaged.json");
            assert_eq!(aside.exists(), damage.is_some());
            assert!(!store.folder_of(&id).join("settings.damaged.json").exists());
        }
    }

    #[test]
    fn damaged_settings_come_back_from_a_checkpoint_and_the_newest_blocks_are_kept() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.checkpoint(&id, Kind::Asked, None).unwrap();
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        store.set_start_with_pi(&id, true).unwrap();
        fs::write(store.folder_of(&id).join(SETTINGS_FILE), "{\"form").unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        let found = again.get(&id).unwrap();
        assert_eq!((found.revision, found.workspace.get()), (2, r#"{"v":2}"#));
        assert_eq!((found.name.as_str(), found.start_with_pi), ("Alarm", false));
        let aside = store.folder_of(&id).join("settings.damaged.json");
        assert_eq!(fs::read_to_string(aside).unwrap(), "{\"form");
        assert!(!store.folder_of(&id).join("blocks.damaged.json").exists());
    }

    /// Blocks that a second page tried to save, and that were turned down, kept as a checkpoint.
    fn turned_down(store: &Store, id: &ProjectId, workspace: &str) {
        store.keep_aside(id, workspace).unwrap();
        assert_eq!(store.checkpoints(id).unwrap()[0].kind, Kind::OtherPage);
    }

    #[test]
    fn damaged_blocks_come_back_from_the_project_s_own_checkpoint_not_another_page_s() {
        for damage in [Some("{\"revi"), None] {
            let (folder, store) = store();
            let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
            store.checkpoint(&id, Kind::Run, None).unwrap();
            turned_down(&store, &id, r#"{"v":9}"#);
            let file = store.folder_of(&id).join(BLOCKS_FILE);
            match damage {
                Some(text) => fs::write(&file, text).unwrap(),
                None => fs::remove_file(&file).unwrap(),
            }
            let again = Store::open(folder.path()).unwrap();
            assert!(again.problems().is_empty(), "{:?}", again.problems());
            let found = again.get(&id).unwrap();
            assert_eq!((found.revision, found.workspace.get()), (1, r#"{"v":1}"#));
            assert_eq!(found.name, "Alarm");
        }
    }

    #[test]
    fn damaged_blocks_come_back_from_another_page_s_checkpoint_if_there_is_no_other() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        turned_down(&store, &id, r#"{"v":9}"#);
        assert_eq!(store.checkpoints(&id).unwrap().len(), 1);
        fs::write(store.folder_of(&id).join(BLOCKS_FILE), "{\"revi").unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        let found = again.get(&id).unwrap();
        assert_eq!(
            (found.name.as_str(), found.workspace.get()),
            ("Alarm", r#"{"v":9}"#)
        );
    }

    #[test]
    fn damaged_settings_take_the_name_from_the_newest_checkpoint_of_any_kind() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.checkpoint(&id, Kind::Run, None).unwrap();
        store.rename(&id, "Doorbell").unwrap();
        turned_down(&store, &id, r#"{"v":9}"#);
        fs::write(store.folder_of(&id).join(SETTINGS_FILE), "{\"form").unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        let found = again.get(&id).unwrap();
        assert_eq!((found.revision, found.workspace.get()), (1, r#"{"v":1}"#));
        assert_eq!(found.name, "Doorbell");
    }

    #[test]
    fn a_newer_checkpoint_that_cant_be_read_is_passed_over_in_a_rescue() {
        let (folder, store) = store();
        let id = store.create("Alarm", r#"{"v":1}"#).unwrap().id;
        store.checkpoint(&id, Kind::Run, None).unwrap();
        store.save(&id, 1, r#"{"v":2}"#).unwrap();
        let damaged = store.checkpoint(&id, Kind::Asked, None).unwrap();
        turned_down(&store, &id, r#"{"v":9}"#);
        let checkpoints = store.checkpoints_of(&id);
        fs::write(checkpoints.path(damaged).unwrap(), "{").unwrap();
        fs::remove_file(store.folder_of(&id).join(BLOCKS_FILE)).unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        assert_eq!(again.get(&id).unwrap().workspace.get(), r#"{"v":1}"#);
    }

    #[test]
    fn a_damaged_one_file_project_comes_back_from_its_newest_checkpoint() {
        let (folder, store) = store();
        let id = one_file_project(&store, 1, "Alarm", r#"{"v":1}"#);
        let store = Store::open(folder.path()).unwrap();
        store.checkpoint(&id, Kind::Asked, None).unwrap();
        fs::write(store.folder_of(&id).join(OLD_FILE), "{\"form").unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert!(again.problems().is_empty(), "{:?}", again.problems());
        assert_eq!(again.get(&id).unwrap().workspace.get(), r#"{"v":1}"#);
        assert_eq!(
            files_of(&again, &id),
            [BLOCKS_FILE, "project.damaged.json", SETTINGS_FILE]
        );
    }

    #[test]
    fn a_deleted_project_removed_for_good_leaves_the_others() {
        let (folder, store) = store();
        let ids = ["A", "B", "C", "Kept"].map(|name| store.create(name, EMPTY).unwrap().id);
        for id in &ids[..3] {
            store.delete(id).unwrap();
        }
        let mut changes = store.changes();
        changes.mark_unchanged();
        store.remove_deleted(&ids[1]).unwrap();
        assert!(changes.has_changed().unwrap(), "pages weren't told");
        assert_eq!(names(&store.deleted().unwrap()), ["C", "A"]);
        assert_eq!(names(&store.list()), ["Kept"]);
        // It is gone for good: it can't come back, or be removed again.
        let missing: ZonkError = StoreError::ProjectMissing.into();
        assert_eq!(store.undelete(&ids[1]).map(drop), Err(missing.clone()));
        assert_eq!(store.remove_deleted(&ids[1]), Err(missing.clone()));
        // A project that isn't in the trash is never touched, and neither is one never made.
        assert_eq!(store.remove_deleted(&ids[3]), Err(missing.clone()));
        assert_eq!(store.remove_deleted(&nobody()), Err(missing));
        assert_eq!(store.get(&ids[3]).unwrap().name, "Kept");
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(names(&again.deleted().unwrap()), ["C", "A"]);
        assert_eq!(names(&again.list()), ["Kept"]);
    }

    #[test]
    fn emptying_the_trash_leaves_no_deleted_project_and_every_other_one() {
        let (folder, store) = store();
        let mut changes = store.changes();
        // An empty trash is emptied without a word.
        changes.mark_unchanged();
        assert_eq!(store.empty_trash(), Ok(0));
        assert!(!changes.has_changed().unwrap(), "nothing changed");
        let ids = ["A", "B", "Kept"].map(|name| store.create(name, r#"{"v":1}"#).unwrap().id);
        store.delete(&ids[0]).unwrap();
        store.delete(&ids[1]).unwrap();
        changes.mark_unchanged();
        assert_eq!(store.empty_trash(), Ok(2));
        assert!(changes.has_changed().unwrap(), "pages weren't told");
        assert!(store.deleted().unwrap().is_empty());
        assert_eq!(
            store.undelete(&ids[0]).map(drop),
            Err(StoreError::ProjectMissing.into())
        );
        assert_eq!(store.get(&ids[2]).unwrap().workspace.get(), r#"{"v":1}"#);
        // The trash is still there to take the next one.
        store.delete(&ids[2]).unwrap();
        assert_eq!(names(&store.deleted().unwrap()), ["Kept"]);
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(names(&again.deleted().unwrap()), ["Kept"]);
        assert!(again.list().is_empty());
    }
}
