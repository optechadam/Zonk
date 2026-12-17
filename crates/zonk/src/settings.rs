//! Reads the two settings files. One is for whoever looks after the Pi, and one is for the
//! teacher, on the part of the SD card that any computer can open.

use std::{
    fs,
    io::ErrorKind,
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
};

use serde::Deserialize;
use zonk_errors::ZonkError;

const MACHINE_FILE: &str = "/etc/zonk/zonk.toml";
const HOSTNAME_FILE: &str = "/etc/hostname";
/// The last teacher's settings that worked, kept with the projects.
const COPY: &str = "last-settings.toml";

/// Settings for the machine, in `/etc/zonk/zonk.toml`. Each has a default.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Machine {
    /// The port the editor is on.
    pub port: u16,
    /// The network address it listens on.
    pub address: IpAddr,
    /// Where projects are kept.
    pub data_folder: PathBuf,
    /// The teacher's folder: its `settings.toml`, and module files in `modules`.
    pub teacher_folder: PathBuf,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            port: 80,
            address: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            data_folder: "/var/lib/zonk".into(),
            teacher_folder: "/boot/firmware/zonk".into(),
        }
    }
}

/// The teacher's settings, in `zonk/settings.toml` on the SD card.
#[derive(Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Teacher {
    /// The Pi's name on the network. Without one, the system's own name is used.
    pub name: Option<String>,
    /// What students type to open the editor.
    pub class_code: Option<String>,
}

impl Machine {
    /// Reads the settings from a file, or from the usual place. Only the usual file may be
    /// missing.
    pub fn read(file: Option<&str>) -> Result<Self, ZonkError> {
        let path = Path::new(file.unwrap_or(MACHINE_FILE));
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|error| bad(path, &error)),
            Err(error) if error.kind() == ErrorKind::NotFound && file.is_none() => {
                Ok(Self::default())
            }
            Err(error) => Err(bad(path, &error)),
        }
    }
}

impl Teacher {
    /// Reads the teacher's settings. If they can't be used, the last ones that could are, along
    /// with what is wrong.
    pub fn read(machine: &Machine) -> (Self, Option<ZonkError>) {
        let file = machine.teacher_folder.join("settings.toml");
        let copy = machine.data_folder.join(COPY);
        let text = fs::read_to_string(&file).map_err(|error| bad(&file, &error));
        let read = text.and_then(|text| {
            let teacher = toml::from_str(&text).map_err(|error| bad(&file, &error))?;
            Ok((text, teacher))
        });
        match read {
            Ok((text, teacher)) => {
                let kept = zonk_web::write_private(&copy, text.as_bytes());
                (teacher, kept.err().map(|error| bad(&copy, &error)))
            }
            Err(error) => {
                let last = fs::read_to_string(&copy).ok();
                let last = last.and_then(|text| toml::from_str(&text).ok());
                (last.unwrap_or_default(), Some(error))
            }
        }
    }

    /// The Pi's name on the network.
    pub fn name(&self) -> String {
        let system = || fs::read_to_string(HOSTNAME_FILE).unwrap_or_default();
        let name = self.name.clone().unwrap_or_else(system);
        let name = name.trim();
        if name.is_empty() { "zonk" } else { name }.to_owned()
    }
}

/// The teacher's module files, as name and contents, and the ones that can't be read.
pub fn module_files(machine: &Machine) -> (Vec<(String, String)>, Vec<ZonkError>) {
    let folder = machine.teacher_folder.join("modules");
    let mut paths: Vec<PathBuf> = match fs::read_dir(&folder) {
        Ok(found) => found.filter_map(|file| Some(file.ok()?.path())).collect(),
        // Most Pis have no extra modules.
        Err(_none) => Vec::new(),
    };
    paths.retain(|path| path.extension().is_some_and(|end| end == "toml"));
    paths.sort_unstable();
    let (mut files, mut problems) = (Vec::new(), Vec::new());
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match fs::read_to_string(&path) {
            Ok(text) => files.push((name.into_owned(), text)),
            Err(error) => problems.push(ZonkError::BadModule {
                file: name.into_owned(),
                detail: error.to_string(),
            }),
        }
    }
    (files, problems)
}

fn bad(file: &Path, error: &impl ToString) -> ZonkError {
    ZonkError::BadSettings {
        file: file.display().to_string(),
        detail: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> (tempfile::TempDir, Machine) {
        let folder = tempfile::tempdir().unwrap();
        let machine = Machine {
            data_folder: folder.path().join("data"),
            teacher_folder: folder.path().join("card"),
            ..Machine::default()
        };
        fs::create_dir_all(&machine.data_folder).unwrap();
        fs::create_dir_all(machine.teacher_folder.join("modules")).unwrap();
        (folder, machine)
    }

    #[test]
    fn machine_settings_have_defaults_for_what_is_left_out() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("zonk.toml");
        fs::write(&file, "port = 8080\naddress = \"127.0.0.1\"\n").unwrap();
        let machine = Machine::read(file.to_str()).unwrap();
        assert_eq!(
            (machine.port, machine.address.to_string().as_str()),
            (8080, "127.0.0.1")
        );
        assert_eq!(machine.data_folder, Path::new("/var/lib/zonk"));
        for mistake in ["prot = 80", "port = 99999", "port ="] {
            fs::write(&file, mistake).unwrap();
            let result = Machine::read(file.to_str());
            assert!(
                matches!(result, Err(ZonkError::BadSettings { .. })),
                "{mistake}"
            );
        }
        assert!(Machine::read(Some("no-such-file.toml")).is_err());
    }

    #[test]
    fn broken_teacher_settings_leave_the_last_good_ones_in_use() {
        let (_folder, machine) = machine();
        let file = machine.teacher_folder.join("settings.toml");
        let (none, problem) = Teacher::read(&machine);
        assert!(none.class_code.is_none() && problem.is_some());
        fs::write(&file, "name = \"zonk-07\"\nclass_code = \"rocket\"\n").unwrap();
        let (good, problem) = Teacher::read(&machine);
        assert_eq!((good.name().as_str(), problem), ("zonk-07", None));
        fs::write(&file, "class_code = rocket").unwrap();
        let (last, problem) = Teacher::read(&machine);
        assert_eq!(last.class_code.as_deref(), Some("rocket"));
        assert!(matches!(problem, Some(ZonkError::BadSettings { .. })));
    }

    #[test]
    fn a_pi_always_has_a_name() {
        assert!(!Teacher::default().name().is_empty());
        let named = |name: &str| Teacher {
            name: Some(name.into()),
            class_code: None,
        };
        assert_eq!(named(" zonk-07\n").name(), "zonk-07");
        assert_eq!(named("  ").name(), "zonk");
    }

    #[test]
    fn module_files_come_in_order_and_other_files_are_ignored() {
        let (_folder, machine) = machine();
        let folder = machine.teacher_folder.join("modules");
        for file in ["b.toml", "a.toml", "notes.txt"] {
            fs::write(folder.join(file), file).unwrap();
        }
        fs::write(folder.join("c.toml"), [0xff, 0xfe]).unwrap();
        let (files, problems) = module_files(&machine);
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["a.toml", "b.toml"]);
        assert!(matches!(&problems[..], [ZonkError::BadModule { file, .. }] if file == "c.toml"));
        let none = Machine {
            teacher_folder: "/nowhere".into(),
            ..Machine::default()
        };
        assert_eq!(module_files(&none), (Vec::new(), Vec::new()));
    }
}
