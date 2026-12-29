//! Each project's log: what happened when it ran.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Seek, SeekFrom, Write},
    path::PathBuf,
};

use serde::{Deserialize, Serialize};

use crate::{StoreError, files::failed, stamp::Stamp};

pub(crate) const MOST_BYTES: u64 = 1_000_000;
/// How much of a log is read at a time, from its end.
const BLOCK: u64 = 64 * 1024;

/// One line of a log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Seconds since the project started.
    pub seconds: f64,
    /// The date and time.
    pub when: Stamp,
    /// What kind of line it is.
    pub kind: EntryKind,
    /// The words to show.
    pub text: String,
    /// For a problem: its code and technical detail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The block it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
}

/// What sort of line it is. Its name is what the log file holds, so names never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// It started.
    Started,
    /// Someone stopped it.
    Stopped,
    /// It had nothing left to do.
    Finished,
    /// A script stopped.
    Problem,
    /// An output may still be on. Only ending the program can make it safe.
    NotSafe,
    /// A lost sensor answers again.
    SensorBack,
    /// A "write in the log" block.
    Wrote,
    /// Lines were left out.
    LinesSkipped,
}

impl EntryKind {
    /// The name used in logs.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Stopped => "stopped",
            Self::Finished => "finished",
            Self::Problem => "problem",
            Self::NotSafe => "not_safe",
            Self::SensorBack => "sensor_back",
            Self::Wrote => "wrote",
            Self::LinesSkipped => "lines_skipped",
        }
    }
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
    pub fn add(&self, entries: &[Entry]) -> Result<(), StoreError> {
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
        write().map_err(|error| failed(&newest, error))
    }

    /// The newest lines, oldest first. Lines cut short by a power cut are left out.
    pub fn newest(&self, most: usize) -> Result<Vec<Entry>, StoreError> {
        let mut entries: Vec<Entry> = Vec::new();
        // Pages ask often, so only the end is read: newest file first, newest line first.
        for path in self.files().iter().rev() {
            if entries.len() >= most {
                break;
            }
            let file = match File::open(path) {
                Ok(file) => file,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(failed(path, error)),
            };
            let read = read_backwards(file, |line| {
                entries.extend(serde_json::from_slice(line).ok());
                entries.len() >= most
            });
            read.map_err(|error| failed(path, error))?;
        }
        entries.reverse();
        Ok(entries)
    }
}

/// Gives the lines of a file to `take`, newest first, until it answers that it has enough.
/// The file is read from its end a block at a time, so only the blocks that hold those lines
/// are read.
fn read_backwards(
    mut file: impl Read + Seek,
    mut take: impl FnMut(&[u8]) -> bool,
) -> io::Result<()> {
    let mut end = file.seek(SeekFrom::End(0))?;
    // The start of a line that began in a block not read yet.
    let mut unfinished = Vec::new();
    while end > 0 {
        let start = end.saturating_sub(BLOCK);
        file.seek(SeekFrom::Start(start))?;
        let mut text = Vec::new();
        file.by_ref()
            .take(end.saturating_sub(start))
            .read_to_end(&mut text)?;
        text.append(&mut unfinished);
        let mut lines = text.split(|byte| *byte == b'\n');
        // At the start of the file the first line is whole. Before it, it may not be.
        let first = if start > 0 { lines.next() } else { None };
        let whole: Vec<&[u8]> = lines.collect();
        for line in whole.into_iter().rev() {
            if take(line) {
                return Ok(());
            }
        }
        unfinished = first.unwrap_or_default().to_vec();
        end = start;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// Lines as Zonk 0.3.0 wrote them, when a line's kind was text: one of each kind.
    const SAVED: &str = r#"{"seconds":0.0,"when":{"time":1797000000,"sure":true},"kind":"started","text":"Started with ZONK!"}
{"seconds":1.5,"when":{"time":1797000001,"sure":true},"kind":"wrote","text":"10"}
{"seconds":2.0,"when":{"time":1797000002,"sure":true},"kind":"problem","text":"I can't hear the distance sensor on D22. Is it plugged in?","detail":"sensor_no_echo socket=\"D22\" misses=3","block":"ranger"}
{"seconds":2.5,"when":{"time":1797000002,"sure":true},"kind":"sensor_back","text":"The distance sensor on D22 answers again."}
{"seconds":3.0,"when":{"time":1797000003,"sure":false},"kind":"lines_skipped","text":"Some lines were left out."}
{"seconds":3.5,"when":{"time":1797000003,"sure":false},"kind":"not_safe","text":"The buzzer may still be on."}
{"seconds":4.0,"when":{"time":1797000004,"sure":false},"kind":"stopped","text":"Stopped."}
{"seconds":4.0,"when":{"time":1797000004,"sure":false},"kind":"finished","text":"Finished."}"#;

    #[test]
    fn a_log_saved_before_kinds_were_an_enum_still_reads_and_writes_the_same() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("log.jsonl"), format!("{SAVED}\n")).unwrap();
        let log = Log::in_folder(folder.path().to_path_buf());
        let entries = log.newest(20).unwrap();
        let kinds: Vec<EntryKind> = entries.iter().map(|entry| entry.kind).collect();
        assert_eq!(
            kinds,
            [
                EntryKind::Started,
                EntryKind::Wrote,
                EntryKind::Problem,
                EntryKind::SensorBack,
                EntryKind::LinesSkipped,
                EntryKind::NotSafe,
                EntryKind::Stopped,
                EntryKind::Finished,
            ]
        );
        assert_eq!(entries[2].block.as_deref(), Some("ranger"));
        let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
        let written: Vec<String> = entries
            .iter()
            .map(|entry| serde_json::to_string(entry).unwrap())
            .collect();
        assert_eq!(written.join("\n"), SAVED);
        for (line, name) in written.iter().zip(names) {
            assert!(line.contains(&format!(r#""kind":"{name}""#)), "{line}");
        }
    }

    /// Every kind a log can hold keeps the name it was written with, now that printed lines,
    /// which no log ever held, are no kind of log line.
    #[test]
    fn every_kind_in_a_log_written_before_keeps_its_name() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("log.jsonl"), format!("{SAVED}\n")).unwrap();
        let entries = Log::in_folder(folder.path().to_path_buf())
            .newest(20)
            .unwrap();
        let names: Vec<&str> = entries.iter().map(|entry| entry.kind.name()).collect();
        assert_eq!(
            names,
            [
                "started",
                "wrote",
                "problem",
                "sensor_back",
                "lines_skipped",
                "not_safe",
                "stopped",
                "finished",
            ]
        );
    }

    /// A file that counts how much is read from it.
    struct Counted {
        file: Cursor<Vec<u8>>,
        read: usize,
    }

    impl Read for Counted {
        fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
            let read = self.file.read(into)?;
            self.read += read;
            Ok(read)
        }
    }

    impl Seek for Counted {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.file.seek(to)
        }
    }

    /// Every line, newest first, read backwards.
    fn backwards(text: &[u8]) -> Vec<Vec<u8>> {
        let mut lines = Vec::new();
        read_backwards(Cursor::new(text), |line| {
            lines.push(line.to_vec());
            false
        })
        .unwrap();
        lines
    }

    /// Every line, newest first, read the plain way.
    fn plainly(text: &[u8]) -> Vec<Vec<u8>> {
        if text.is_empty() {
            return Vec::new();
        }
        text.split(|byte| *byte == b'\n')
            .rev()
            .map(<[u8]>::to_vec)
            .collect()
    }

    #[test]
    fn a_long_log_is_read_only_at_its_end() {
        let text: Vec<u8> = (0..20_000)
            .flat_map(|number| format!("{number:099}\n").into_bytes())
            .collect();
        let mut file = Counted {
            file: Cursor::new(text.clone()),
            read: 0,
        };
        let mut lines = Vec::new();
        read_backwards(&mut file, |line| {
            lines.push(String::from_utf8(line.to_vec()).unwrap());
            lines.len() == 11
        })
        .unwrap();
        assert_eq!(lines[0], "");
        assert_eq!(lines[1], format!("{:099}", 19_999));
        assert_eq!(lines[10], format!("{:099}", 19_990));
        assert_eq!(file.read, usize::try_from(BLOCK).unwrap());
        assert!(file.read * 20 < text.len(), "read {} bytes", file.read);
    }

    #[test]
    fn lines_across_a_block_edge_come_back_whole() {
        let block = usize::try_from(BLOCK).unwrap();
        let varied: Vec<u8> = (0..5_000)
            .flat_map(|number: usize| {
                let mut line = vec![b'a' + u8::try_from(number % 26).unwrap(); number * 37 % 301];
                line.push(b'\n');
                line
            })
            .collect();
        let ends_at_edge = [vec![b'x'; block - 1], b"\n".to_vec(), vec![b'y'; block]].concat();
        let starts_at_edge = [vec![b'x'; block], b"\n".to_vec(), vec![b'y'; 10]].concat();
        let longer_than_blocks =
            [b"a\n".to_vec(), vec![b'z'; block * 3 + 5], b"\nb".to_vec()].concat();
        let texts: [&[u8]; 9] = [
            b"",
            b"\n",
            b"a",
            b"a\nb",
            b"a\n\nb\n",
            &varied,
            &ends_at_edge,
            &starts_at_edge,
            &longer_than_blocks,
        ];
        for text in texts {
            assert!(backwards(text) == plainly(text), "{} bytes", text.len());
        }
    }

    #[test]
    fn reading_stops_as_soon_as_there_are_enough() {
        let mut seen = 0;
        read_backwards(Cursor::new(b"a\nb\nc"), |_| {
            seen += 1;
            seen == 2
        })
        .unwrap();
        assert_eq!(seen, 2);
    }

    fn line(text: &str) -> Entry {
        Entry {
            seconds: 1.5,
            when: Stamp::default(),
            kind: EntryKind::Wrote,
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
            Err(StoreError::StorageFailed { .. })
        ));
        fs::create_dir_all(folder.path().join("gone/log.jsonl")).unwrap();
        assert!(log.newest(1).is_err());
    }
}
