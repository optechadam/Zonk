//! Earlier copies of one project.

use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use zonk_util::log::log_failure;

use crate::{
    StoreError,
    files::{failed, names_in, write_text},
    stamp::Stamp,
};

const MOST_AUTOMATIC: usize = 20;
const MOST_NAMED: usize = 20;

/// Why a checkpoint was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// ZONK! was pressed.
    Run,
    /// Time had passed while blocks were changing.
    Time,
    /// The kid asked for it.
    Asked,
    /// The blocks were about to be replaced.
    Before,
    /// Another page's changes, which didn't fit with the newest ones.
    OtherPage,
}

/// A checkpoint without its blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Checkpoint {
    /// Its number. Newer ones are higher.
    pub number: u64,
    /// Why it was made.
    pub kind: Kind,
    /// The name the kid gave it, if any.
    pub name: Option<String>,
    /// When it was made.
    pub made: Stamp,
}

/// A checkpoint as it is on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub(crate) kind: Kind,
    pub(crate) name: Option<String>,
    /// The project's name at the time, in case its own file is ever lost.
    pub(crate) project: String,
    pub(crate) made: Stamp,
    pub(crate) workspace: Box<RawValue>,
}

/// The end of an automatic checkpoint's file name. A checkpoint's file name says whether it was
/// named, so clearing old ones and making room only list the folder, without reading each file.
const AUTOMATIC: &str = "-auto.json";
/// The end of a named checkpoint's file name.
const NAMED: &str = "-named.json";
/// The end of a checkpoint's file name from before names went in it, such as `00000012.json`.
/// Each is read once, when first listed, and renamed to say what it is.
const OLD: &str = ".json";

/// One checkpoint in the folder, known from its file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    number: u64,
    named: bool,
}

/// The number and whether it was named, from a file name that says.
fn entry(file_name: &str) -> Option<Entry> {
    let (number, named) = match file_name.strip_suffix(NAMED) {
        Some(number) => (number, true),
        None => (file_name.strip_suffix(AUTOMATIC)?, false),
    };
    let number = number.parse().ok()?;
    Some(Entry { number, named })
}

/// The number of a checkpoint in a file from before names went in file names.
fn old_number(file_name: &str) -> Option<u64> {
    file_name.strip_suffix(OLD)?.parse().ok()
}

/// The folder of one project's checkpoints.
pub(crate) struct Checkpoints(PathBuf);

impl Checkpoints {
    pub(crate) fn of(project: &Path) -> Self {
        Self(project.join("checkpoints"))
    }

    /// Where a checkpoint goes, by whether it was named.
    fn file(&self, number: u64, named: bool) -> PathBuf {
        let end = if named { NAMED } else { AUTOMATIC };
        self.0.join(format!("{number:08}{end}"))
    }

    fn old_file(&self, number: u64) -> PathBuf {
        self.0.join(format!("{number:08}{OLD}"))
    }

    /// Every file a checkpoint could be in, the one to read first first. Naming a checkpoint
    /// writes its named file before removing the automatic one, so for a moment there can be both.
    fn files(&self, number: u64) -> [PathBuf; 3] {
        [
            self.file(number, true),
            self.file(number, false),
            self.old_file(number),
        ]
    }

    /// The checkpoints in the folder, oldest first. A file from before names went in file names
    /// is read and renamed here, once.
    fn entries(&self) -> Result<Vec<Entry>, StoreError> {
        let mut found = BTreeMap::new();
        let mut old = Vec::new();
        for file_name in names_in(&self.0)? {
            if let Some(Entry { number, named }) = entry(&file_name) {
                *found.entry(number).or_insert(named) |= named;
            } else if let Some(number) = old_number(&file_name) {
                old.push(number);
            }
        }
        for number in old {
            found
                .entry(number)
                .or_insert_with(|| self.sort_out_old(number));
        }
        Ok(found
            .into_iter()
            .map(|(number, named)| Entry { number, named })
            .collect())
    }

    /// Reads an old checkpoint to see whether it was named, and renames its file to say so.
    /// One that can't be read counts as automatic, so it is cleared away in time like the rest.
    fn sort_out_old(&self, number: u64) -> bool {
        let old = self.old_file(number);
        let named = matches!(read(&old), Ok(saved) if saved.name.is_some());
        let renamed =
            fs::rename(&old, self.file(number, named)).map_err(|error| failed(&old, error));
        log_failure(renamed, "an old checkpoint wasn't renamed");
        named
    }

    /// The file a checkpoint is in, if it is there.
    #[cfg(test)]
    pub(crate) fn path(&self, number: u64) -> Option<PathBuf> {
        self.files(number).into_iter().find(|file| file.exists())
    }

    /// One checkpoint. `CheckpointMissing` if it isn't there, or is damaged, which the log notes.
    /// `StorageFailed` if the card won't give it back.
    pub(crate) fn get(&self, number: u64) -> Result<Saved, StoreError> {
        for file in self.files(number) {
            match read(&file) {
                Err(StoreError::CheckpointMissing) if !file.exists() => {}
                got => return got,
            }
        }
        Err(StoreError::CheckpointMissing)
    }

    /// One checkpoint, or nothing if it can't be read. A failure other than a missing file is
    /// noted in the log.
    fn readable(&self, number: u64) -> Option<Saved> {
        match self.get(number) {
            Err(StoreError::CheckpointMissing) => None,
            got => log_failure(got, "a checkpoint was left out"),
        }
    }

    /// Every checkpoint that can be read, newest first.
    pub(crate) fn list(&self) -> Result<Vec<Checkpoint>, StoreError> {
        let entries = self.entries()?.into_iter().rev();
        Ok(entries
            .filter_map(|Entry { number, .. }| {
                let saved = self.readable(number)?;
                Some(Checkpoint {
                    number,
                    kind: saved.kind,
                    name: saved.name,
                    made: saved.made,
                })
            })
            .collect())
    }

    /// The newest checkpoint that can be read.
    pub(crate) fn newest(&self) -> Result<Option<(u64, Saved)>, StoreError> {
        let mut entries = self.entries()?.into_iter().rev();
        Ok(entries.find_map(|Entry { number, .. }| Some((number, self.readable(number)?))))
    }

    /// Keeps a copy and returns its number. A copy that is the same as the newest one isn't kept
    /// twice. `keep` is never cleared away, because the Pi may start with it.
    pub(crate) fn add(&self, mut saved: Saved, keep: Option<u64>) -> Result<u64, StoreError> {
        let newest = self.newest()?;
        if let Some((number, last)) = &newest
            && last.workspace.get() == saved.workspace.get()
        {
            if saved.name.is_some() {
                saved.made = last.made;
                self.write(*number, &saved)?;
            }
            return Ok(*number);
        }
        fs::create_dir_all(&self.0).map_err(|error| failed(&self.0, error))?;
        let number = self
            .entries()?
            .last()
            .map_or(1, |last| last.number.saturating_add(1));
        self.write(number, &saved)?;
        self.clear_old(keep)?;
        Ok(number)
    }

    /// Writes a checkpoint to the file its name calls for, then removes any other file it was in.
    fn write(&self, number: u64, saved: &Saved) -> Result<(), StoreError> {
        let file = self.file(number, saved.name.is_some());
        let text = serde_json::to_string(saved).map_err(|error| failed(&file, error.into()))?;
        write_text(&file, &text)?;
        for other in self
            .files(number)
            .into_iter()
            .filter(|other| *other != file)
        {
            remove_if_there(&other)?;
        }
        Ok(())
    }

    fn clear_old(&self, keep: Option<u64>) -> Result<(), StoreError> {
        let (named, automatic): (Vec<_>, Vec<_>) = self
            .entries()?
            .into_iter()
            .rev()
            .partition(|found| found.named);
        let extra = automatic.iter().skip(MOST_AUTOMATIC);
        let extra = extra.chain(named.iter().skip(MOST_NAMED));
        for old in extra.filter(|old| Some(old.number) != keep) {
            self.remove(old.number)?;
        }
        Ok(())
    }

    /// Removes every file a checkpoint is in.
    fn remove(&self, number: u64) -> Result<(), StoreError> {
        self.files(number)
            .iter()
            .try_for_each(|file| remove_if_there(file))
    }

    /// Removes the oldest automatic checkpoint, to make room. Returns whether there was one.
    pub(crate) fn remove_oldest(&self, keep: Option<u64>) -> Result<bool, StoreError> {
        let entries = self.entries()?;
        let oldest = entries
            .iter()
            .find(|found| !found.named && Some(found.number) != keep);
        oldest.map_or(Ok(false), |old| self.remove(old.number).map(|()| true))
    }
}

/// A checkpoint from one file. `CheckpointMissing` if it isn't there, or is damaged, which the
/// log notes. `StorageFailed` if the card won't give it back.
fn read(file: &Path) -> Result<Saved, StoreError> {
    let text = fs::read_to_string(file).map_err(|error| match error.kind() {
        ErrorKind::NotFound => StoreError::CheckpointMissing,
        _ => failed(file, error),
    })?;
    serde_json::from_str(&text).map_err(|error| {
        tracing::warn!(%error, file = %file.display(), "a checkpoint is damaged");
        StoreError::CheckpointMissing
    })
}

fn remove_if_there(file: &Path) -> Result<(), StoreError> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(file, error)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use zonk_util::log::logged;

    use super::*;

    fn copy(blocks: u64, name: Option<&str>) -> Saved {
        Saved {
            kind: Kind::Time,
            name: name.map(String::from),
            project: "Alarm".into(),
            made: Stamp::default(),
            workspace: RawValue::from_string(format!("{{\"n\":{blocks}}}")).unwrap(),
        }
    }

    #[test]
    fn the_newest_of_each_sort_are_kept_and_the_startup_copy_always_is() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        for number in 1..=50 {
            let name = (number % 2 == 0).then_some("works");
            assert_eq!(checkpoints.add(copy(number, name), Some(1)), Ok(number));
        }
        let left: Vec<u64> = checkpoints
            .list()
            .unwrap()
            .iter()
            .map(|c| c.number)
            .collect();
        // 20 named (12 to 50), 20 automatic (11 to 49) and the first.
        assert_eq!(left.len(), 41);
        assert_eq!((left[0], left[39], left[40]), (50, 11, 1));
    }

    #[test]
    fn the_same_blocks_are_kept_once_and_can_still_get_a_name() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        for name in [None, None, Some("works great"), None] {
            assert_eq!(checkpoints.add(copy(7, name), None), Ok(1));
        }
        let all = checkpoints.list().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name.as_deref(), Some("works great"));
    }

    #[test]
    fn a_damaged_checkpoint_is_left_out() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        checkpoints.add(copy(1, None), None).unwrap();
        checkpoints.add(copy(2, None), None).unwrap();
        fs::write(checkpoints.path(2).unwrap(), "{").unwrap();
        let (all, notes) = logged(|| checkpoints.list().unwrap());
        assert_eq!(all.len(), 1);
        assert!(notes.contains("a checkpoint is damaged"), "{notes}");
        assert!(notes.contains("00000002-auto.json"), "{notes}");
        assert_eq!(checkpoints.newest().unwrap().unwrap().0, 1);
        assert_eq!(
            checkpoints.get(2).err(),
            Some(StoreError::CheckpointMissing)
        );
        assert_eq!(checkpoints.add(copy(3, None), None), Ok(3));
    }

    #[test]
    fn a_missing_checkpoint_is_gone_without_a_note() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        let (got, notes) = logged(|| checkpoints.get(7));
        assert_eq!(got.err(), Some(StoreError::CheckpointMissing));
        assert_eq!(notes, "");
    }

    #[test]
    fn a_checkpoint_the_card_wont_give_back_is_a_storage_failure_and_noted_when_left_out() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        checkpoints.add(copy(1, None), None).unwrap();
        checkpoints.add(copy(2, None), None).unwrap();
        // A folder where the file should be can't be read as one, even by root.
        let file = checkpoints.path(2).unwrap();
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(matches!(
            checkpoints.get(2),
            Err(StoreError::StorageFailed { .. })
        ));
        let (newest, notes) = logged(|| checkpoints.newest().unwrap());
        assert_eq!(newest.unwrap().0, 1);
        assert!(notes.contains("a checkpoint was left out"), "{notes}");
    }

    /// The checkpoints' file names, oldest first.
    fn file_names(checkpoints: &Checkpoints) -> Vec<String> {
        names_in(&checkpoints.0).unwrap()
    }

    #[test]
    fn a_checkpoint_s_file_name_says_whether_it_was_named() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        checkpoints.add(copy(1, None), None).unwrap();
        checkpoints.add(copy(2, Some("works")), None).unwrap();
        assert_eq!(
            file_names(&checkpoints),
            ["00000001-auto.json", "00000002-named.json"]
        );
    }

    #[test]
    fn naming_a_checkpoint_later_moves_it_to_a_named_file() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        checkpoints.add(copy(1, None), None).unwrap();
        checkpoints.add(copy(1, Some("works")), None).unwrap();
        assert_eq!(file_names(&checkpoints), ["00000001-named.json"]);
        assert_eq!(checkpoints.get(1).unwrap().name.as_deref(), Some("works"));
    }

    #[test]
    fn a_checkpoint_left_in_both_files_reads_as_named_and_goes_away_whole() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        checkpoints.add(copy(1, Some("works")), None).unwrap();
        checkpoints.add(copy(2, None), None).unwrap();
        // As if the Pi lost power while naming checkpoint 2.
        let automatic = checkpoints.file(2, false);
        let text = serde_json::to_string(&copy(2, Some("too"))).unwrap();
        fs::write(checkpoints.file(2, true), text).unwrap();
        let all = checkpoints.list().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name.as_deref(), Some("too"));
        assert!(automatic.exists());
        assert_eq!(checkpoints.remove_oldest(None), Ok(false), "both are named");
        checkpoints.remove(2).unwrap();
        assert_eq!(file_names(&checkpoints), ["00000001-named.json"]);
    }

    #[test]
    fn old_checkpoints_still_read_and_are_renamed_once() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        fs::create_dir_all(&checkpoints.0).unwrap();
        for (number, name) in [(1, Some("first")), (2, None)] {
            let text = serde_json::to_string(&copy(number, name)).unwrap();
            fs::write(checkpoints.old_file(number), text).unwrap();
        }
        fs::write(checkpoints.old_file(3), "{").unwrap();
        fs::write(checkpoints.0.join("notes.txt"), "not a checkpoint").unwrap();
        let (all, _) = logged(|| checkpoints.list().unwrap());
        let names: Vec<_> = all.iter().map(|c| (c.number, c.name.as_deref())).collect();
        assert_eq!(names, [(2, None), (1, Some("first"))]);
        assert_eq!(
            file_names(&checkpoints),
            [
                "00000001-named.json",
                "00000002-auto.json",
                "00000003-auto.json",
                "notes.txt"
            ],
            "the damaged one counts as automatic, to be cleared away in time"
        );
        assert_eq!(checkpoints.add(copy(4, None), None), Ok(4));
    }

    #[test]
    fn an_old_checkpoint_that_cant_be_renamed_is_noted_and_left_where_it_was() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        fs::create_dir_all(&checkpoints.0).unwrap();
        let text = serde_json::to_string(&copy(1, Some("first"))).unwrap();
        fs::write(checkpoints.old_file(1), text).unwrap();
        // A folder with something in it can't be renamed over, even by root.
        fs::create_dir_all(checkpoints.file(1, true).join("in the way")).unwrap();
        let (named, notes) = logged(|| checkpoints.sort_out_old(1));
        assert!(named);
        assert!(
            notes.contains("an old checkpoint wasn't renamed"),
            "{notes}"
        );
        assert!(checkpoints.old_file(1).exists(), "left where it was");
    }

    #[test]
    fn clearing_old_checkpoints_goes_by_file_names_without_reading_them() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        fs::create_dir_all(&checkpoints.0).unwrap();
        // Files that can't be read as checkpoints are still cleared by their names.
        for number in 1..=25 {
            fs::write(checkpoints.file(number, false), "{").unwrap();
        }
        for number in 26..=30 {
            fs::write(checkpoints.file(number, true), "{").unwrap();
        }
        let (added, _) = logged(|| checkpoints.add(copy(31, None), Some(1)));
        assert_eq!(added, Ok(31));
        let left = file_names(&checkpoints);
        assert_eq!(left.len(), 1 + 20 + 5, "{left:?}");
        assert_eq!(left[0], "00000001-auto.json", "the one the Pi starts with");
        assert_eq!(
            left[1], "00000007-auto.json",
            "the newest 20 automatic ones"
        );
        assert_eq!(checkpoints.remove_oldest(Some(1)), Ok(true));
        assert_eq!(file_names(&checkpoints)[1], "00000008-auto.json");
    }

    #[test]
    fn a_file_name_says_a_checkpoint_s_number_and_whether_it_was_named() {
        let entries = ["00000012-auto.json", "00000013-named.json", "7-auto.json"];
        let entries: Vec<_> = entries.iter().filter_map(|name| entry(name)).collect();
        let found: Vec<_> = entries.iter().map(|e| (e.number, e.named)).collect();
        assert_eq!(found, [(12, false), (13, true), (7, false)]);
        for not_one in ["x-auto.json", "12-auto.txt", "-named.json", "12.json", "12"] {
            assert_eq!(entry(not_one), None, "{not_one}");
        }
        assert_eq!(old_number("00000012.json"), Some(12));
        assert_eq!(old_number("00000012-auto.json"), None);
    }

    #[test]
    fn room_is_made_from_the_oldest_automatic_ones_only() {
        let folder = tempfile::tempdir().unwrap();
        let checkpoints = Checkpoints::of(folder.path());
        for (blocks, name) in [(1, Some("first")), (2, None), (3, None)] {
            checkpoints.add(copy(blocks, name), None).unwrap();
        }
        assert_eq!(checkpoints.remove_oldest(Some(2)), Ok(true));
        assert_eq!(checkpoints.remove_oldest(Some(2)), Ok(false));
        let left: Vec<u64> = checkpoints
            .list()
            .unwrap()
            .iter()
            .map(|c| c.number)
            .collect();
        assert_eq!(left, [2, 1]);
    }
}
