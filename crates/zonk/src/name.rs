//! `zonk set-name`: gives the Pi the name from the teacher's settings. It needs root, so the
//! package runs it on its own, before the network starts and before Zonk does.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use zonk_errors::ZonkError;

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
        let hosts = fs::read_to_string(&self.hosts).unwrap_or_default();
        write_if_new(&self.hosts, &hosts, &with_name(&hosts, name))?;
        for file in [&self.hostname, &self.kernel] {
            let now = fs::read_to_string(file).unwrap_or_default();
            write_if_new(file, &now, &format!("{name}\n"))?;
        }
        Ok(())
    }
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
fn write_if_new(file: &Path, now: &str, new: &str) -> Result<(), ZonkError> {
    if now == new {
        return Ok(());
    }
    let failed = |error: io::Error| ZonkError::StorageFailed {
        detail: format!("{}: {error}", file.display()),
    };
    fs::write(file, new).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_name_that_is_set_already_is_not_written_again() {
        let file = Path::new("/nowhere/hostname");
        assert_eq!(write_if_new(file, "zonk-07\n", "zonk-07\n"), Ok(()));
        let failed = write_if_new(file, "", "zonk-07\n");
        assert!(matches!(failed, Err(ZonkError::StorageFailed { .. })));
    }
}
