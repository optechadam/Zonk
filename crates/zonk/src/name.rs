//! `zonk set-name`: gives the Pi the name from the teacher's settings. It needs root, so the
//! package runs it on its own, before the network starts and before Zonk does.

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use zonk_errors::ZonkError;
use zonk_store::StoreError;
use zonk_util::files::{Readers, write_whole};

use crate::settings::{Machine, Teacher};

/// Where Debian expects a computer's own name to point.
const OWN_ADDRESS: &str = "127.0.1.1";

/// The places where the system keeps its name.
struct Places {
    /// The name after the next restart.
    hostname: PathBuf,
    /// What the Pi itself looks names up in.
    hosts: PathBuf,
    /// The name now.
    kernel: PathBuf,
}

/// Names this Pi. Without a name in the settings, it keeps the one it has.
pub fn run() -> Result<(), ZonkError> {
    let places = Places {
        hostname: "/etc/hostname".into(),
        hosts: "/etc/hosts".into(),
        kernel: "/proc/sys/kernel/hostname".into(),
    };
    Teacher::wanted_name(&Machine::read(None)?)?.map_or(Ok(()), |name| places.set(&name))
}

impl Places {
    fn set(&self, name: &str) -> Result<(), ZonkError> {
        let hosts = read_names(&self.hosts)?;
        write_if_new(&self.hosts, &hosts, &with_name(&hosts, name), replace)?;
        let line = format!("{name}\n");
        write_if_new(&self.hostname, &read_names(&self.hostname)?, &line, replace)?;
        // The name now isn't a file on the card, so it can only be written where it is.
        let in_place = |file: &Path, text: &str| fs::write(file, text);
        write_if_new(&self.kernel, &read_names(&self.kernel)?, &line, in_place)
    }
}

/// What a file says now. One that isn't there yet says nothing. Any other failure stops
/// everything, so that names which can't be read are never written over.
fn read_names(file: &Path) -> Result<String, ZonkError> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(failed(file, error)),
    }
}

/// Writes a whole new file in place of the old one, so a power cut can't leave half of it.
fn replace(file: &Path, text: &str) -> io::Result<()> {
    write_whole(file, text.as_bytes(), Readers::Everyone)
}

/// The same list of names, with this one for the Pi itself.
fn with_name(hosts: &str, name: &str) -> String {
    let own = format!("{OWN_ADDRESS}\t{name}");
    let is_own = |line: &str| line.split_whitespace().next() == Some(OWN_ADDRESS);
    let others = hosts.lines().filter(|line| !is_own(line));
    let lines: Vec<&str> = others.chain([own.as_str()]).collect();
    lines.join("\n") + "\n"
}

/// Spares the SD card when nothing changes, which is nearly every time.
fn write_if_new(
    file: &Path,
    now: &str,
    new: &str,
    write: impl FnOnce(&Path, &str) -> io::Result<()>,
) -> Result<(), ZonkError> {
    if now == new {
        return Ok(());
    }
    write(file, new).map_err(|error| failed(file, error))
}

fn failed(file: &Path, error: io::Error) -> ZonkError {
    StoreError::failed(file.display(), error).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_storage_failed(result: &Result<(), ZonkError>) -> bool {
        matches!(
            result.as_ref().map_err(ZonkError::downcast_ref),
            Err(Some(StoreError::StorageFailed { .. }))
        )
    }

    fn places(folder: &Path) -> Places {
        Places {
            hostname: folder.join("hostname"),
            hosts: folder.join("hosts"),
            kernel: folder.join("kernel"),
        }
    }

    #[test]
    fn the_name_is_set_everywhere_and_other_names_stay() {
        let folder = tempfile::tempdir().unwrap();
        let places = places(folder.path());
        fs::write(&places.hostname, "raspberrypi\n").unwrap();
        fs::write(
            &places.hosts,
            "127.0.0.1\tlocalhost\n127.0.1.1\traspberrypi\n\n192.0.2.5 printer\n",
        )
        .unwrap();
        for _twice in 0..2 {
            places.set("zonk-07").unwrap();
            let read = |file: &PathBuf| fs::read_to_string(file).unwrap();
            assert_eq!(read(&places.hostname), "zonk-07\n");
            assert_eq!(read(&places.kernel), "zonk-07\n");
            assert_eq!(
                read(&places.hosts),
                "127.0.0.1\tlocalhost\n\n192.0.2.5 printer\n127.0.1.1\tzonk-07\n"
            );
        }
    }

    #[test]
    fn names_that_cant_be_read_are_left_as_they_are() {
        let folder = tempfile::tempdir().unwrap();
        let places = places(folder.path());
        // Not text, so it can't be read as names, but it can still be written over.
        let hosts = b"127.0.0.1\tlocalhost\n\xff\n".as_slice();
        fs::write(&places.hosts, hosts).unwrap();
        let result = places.set("zonk-07");
        assert!(is_storage_failed(&result), "{result:?}");
        assert_eq!(fs::read(&places.hosts).unwrap(), hosts);
    }

    #[test]
    fn names_are_written_whole_and_can_be_read_by_everyone() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let places = places(folder.path());
        places.set("zonk-07").unwrap();
        for file in [&places.hosts, &places.hostname] {
            let mode = fs::metadata(file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o644, "{}", file.display());
        }
        let mut names: Vec<_> = fs::read_dir(folder.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["hostname", "hosts", "kernel"]);
    }

    #[test]
    fn a_name_that_is_set_already_is_not_written_again() {
        let file = Path::new("/nowhere/hostname");
        assert_eq!(
            write_if_new(file, "zonk-07\n", "zonk-07\n", replace),
            Ok(())
        );
        let failed = write_if_new(file, "", "zonk-07\n", replace);
        assert!(is_storage_failed(&failed), "{failed:?}");
    }
}
