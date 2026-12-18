//! Each project's log: what happened when it ran.

use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};
use zonk_errors::ZonkError;

use crate::{files::failed, stamp::Stamp};

const MOST_BYTES: u64 = 1_000_000;

/// One line of a log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Seconds since the project started.
    pub seconds: f64,
    /// The date and time.
    pub when: Stamp,
    /// What kind of line it is, such as `started` or `problem`.
    pub kind: String,
    /// The words to show.
    pub text: String,
    /// For a problem: its code and technical detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The block it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
}

/// One project's log. It is at most 1 MB, plus one older file.
#[derive(Debug, Clone)]
pub struct Log {
    folder: PathBuf,
}

impl Log {
    pub(crate) const fn in_folder(folder: PathBuf) -> Self {
        Self { folder }
    }

    fn files(&self) -> [PathBuf; 2] {
        ["log.old.jsonl", "log.jsonl"].map(|name| self.folder.join(name))
    }

    /// Adds lines at the end. `StorageFailed` if the project was deleted.
    pub fn add(&self, entries: &[Entry]) -> Result<(), ZonkError> {
        let [old, newest] = self.files();
        let write = || -> io::Result<()> {
            if fs::metadata(&newest).is_ok_and(|about| about.len() >= MOST_BYTES) {
                fs::rename(&newest, &old)?;
            }
            // A new line first, in case a power cut left the last one unfinished.
            let mut text = vec![b'\n'];
            for entry in entries {
                serde_json::to_writer(&mut text, entry)?;
                text.push(b'\n');
            }
            let mut file = OpenOptions::new().append(true).create(true).open(&newest)?;
            file.write_all(&text)?;
            file.sync_data()
        };
        write().map_err(|error| failed(&newest, &error))
    }

    /// The newest lines, oldest first. Lines cut short by a power cut are left out.
    pub fn newest(&self, most: usize) -> Result<Vec<Entry>, ZonkError> {
        let mut entries: Vec<Entry> = Vec::new();
        // Pages ask often, so only the end is read: newest file first, newest line first.
        for file in self.files().iter().rev() {
            if entries.len() >= most {
                break;
            }
            let text = match fs::read(file) {
                Ok(text) => text,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(failed(file, &error)),
            };
            let text = String::from_utf8_lossy(&text);
            let wanted = most.saturating_sub(entries.len());
            let lines = text.lines().rev();
            entries.extend(
                lines
                    .filter_map(|line| serde_json::from_str(line).ok())
                    .take(wanted),
            );
        }
        entries.reverse();
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Entry {
        Entry {
            seconds: 1.5,
            when: Stamp::default(),
            kind: "wrote".into(),
            text: text.into(),
            detail: None,
            block: None,
        }
    }

    #[test]
    fn lines_come_back_in_order() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::in_folder(folder.path().into());
        assert!(log.newest(10).unwrap().is_empty());
        log.add(&[line("one"), line("two\nlines")]).unwrap();
        log.add(&[line("three")]).unwrap();
        assert_eq!(log.newest(10).unwrap().len(), 3);
        assert_eq!(log.newest(2).unwrap(), [line("two\nlines"), line("three")]);
    }

    #[test]
    fn a_line_cut_short_is_left_out() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::in_folder(folder.path().into());
        log.add(&[line("one")]).unwrap();
        let path = folder.path().join("log.jsonl");
        let mut text = fs::read(&path).unwrap();
        text.extend(b"{\"seconds\":1,\"te\xff");
        fs::write(&path, text).unwrap();
        log.add(&[line("two")]).unwrap();
        assert_eq!(log.newest(10).unwrap(), [line("one"), line("two")]);
    }

    #[test]
    fn a_full_log_starts_again_and_keeps_one_older_file() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::in_folder(folder.path().into());
        let long = line(&"x".repeat(600_000));
        for _ in 0..6 {
            log.add(std::slice::from_ref(&long)).unwrap();
        }
        assert_eq!(log.newest(100).unwrap().len(), 4);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_deleted_project_has_no_log_to_add_to() {
        let folder = tempfile::tempdir().unwrap();
        let log = Log::in_folder(folder.path().join("gone"));
        assert!(matches!(
            log.add(&[line("x")]),
            Err(ZonkError::StorageFailed { .. })
        ));
        fs::create_dir_all(folder.path().join("gone/log.jsonl")).unwrap();
        assert!(log.newest(1).is_err());
    }
}
