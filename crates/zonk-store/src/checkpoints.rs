//! Earlier copies of one project.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use zonk_errors::ZonkError;

use crate::{
    files::{failed, names_in, read, write_whole},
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

/// The folder of one project's checkpoints.
pub(crate) struct Checkpoints(PathBuf);

impl Checkpoints {
    pub(crate) fn of(project: &Path) -> Self {
        Self(project.join("checkpoints"))
    }

    fn file(&self, number: u64) -> PathBuf {
        self.0.join(format!("{number:08}.json"))
    }

    /// The numbers of the checkpoints, oldest first.
    fn numbers(&self) -> Result<Vec<u64>, ZonkError> {
        let names = names_in(&self.0)?;
        let numbers = names.iter().filter_map(|name| name.strip_suffix(".json"));
        Ok(numbers.filter_map(|number| number.parse().ok()).collect())
    }

    /// One checkpoint. `CheckpointMissing` if it isn't there or is damaged.
    pub(crate) fn get(&self, number: u64) -> Result<Saved, ZonkError> {
        let text = read(&self.file(number)).map_err(|_gone| ZonkError::CheckpointMissing)?;
        serde_json::from_str(&text).map_err(|_damaged| ZonkError::CheckpointMissing)
    }

    /// Every checkpoint that can be read, newest first.
    pub(crate) fn list(&self) -> Result<Vec<Checkpoint>, ZonkError> {
        let numbers = self.numbers()?.into_iter().rev();
        Ok(numbers
            .filter_map(|number| {
                let saved = self.get(number).ok()?;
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
    pub(crate) fn newest(&self) -> Result<Option<(u64, Saved)>, ZonkError> {
        let mut numbers = self.numbers()?.into_iter().rev();
        Ok(numbers.find_map(|number| Some((number, self.get(number).ok()?))))
    }

    /// Keeps a copy and returns its number. A copy that is the same as the newest one isn't kept
    /// twice. `keep` is never cleared away, because the Pi may start with it.
    pub(crate) fn add(&self, mut saved: Saved, keep: Option<u64>) -> Result<u64, ZonkError> {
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
        fs::create_dir_all(&self.0).map_err(|error| failed(&self.0, &error))?;
        let number = self
            .numbers()?
            .last()
            .map_or(1, |last| last.saturating_add(1));
        self.write(number, &saved)?;
        self.clear_old(keep)?;
        Ok(number)
    }

    fn write(&self, number: u64, saved: &Saved) -> Result<(), ZonkError> {
        let text = serde_json::to_string(saved).map_err(|error| ZonkError::StorageFailed {
            detail: error.to_string(),
        })?;
        write_whole(&self.file(number), &text)
    }

    fn clear_old(&self, keep: Option<u64>) -> Result<(), ZonkError> {
        let all = self.list()?;
        let (named, automatic): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|found| found.name.is_some());
        let extra = automatic.iter().skip(MOST_AUTOMATIC);
        let extra = extra.chain(named.iter().skip(MOST_NAMED));
        for old in extra.filter(|old| Some(old.number) != keep) {
            self.remove(old.number)?;
        }
        Ok(())
    }

    fn remove(&self, number: u64) -> Result<(), ZonkError> {
        let file = self.file(number);
        fs::remove_file(&file).map_err(|error| failed(&file, &error))
    }

    /// Removes the oldest automatic checkpoint, to make room. Returns whether there was one.
    pub(crate) fn remove_oldest(&self, keep: Option<u64>) -> Result<bool, ZonkError> {
        let all = self.list()?;
        let oldest = all
            .iter()
            .rev()
            .find(|found| found.name.is_none() && Some(found.number) != keep);
        oldest.map_or(Ok(false), |old| self.remove(old.number).map(|()| true))
    }
}

#[cfg(test)]
mod tests {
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
        fs::write(checkpoints.file(2), "{").unwrap();
        assert_eq!(checkpoints.list().unwrap().len(), 1);
        assert_eq!(checkpoints.newest().unwrap().unwrap().0, 1);
        assert_eq!(checkpoints.get(2).err(), Some(ZonkError::CheckpointMissing));
        assert_eq!(checkpoints.add(copy(3, None), None), Ok(3));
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
