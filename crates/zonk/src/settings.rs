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
use zonk_modules::ModuleError;

use crate::error::ProgramError;
use zonk_util::files::{Readers, write_whole};
use zonk_web::{Access, Code};

const MACHINE_FILE: &str = "/etc/zonk/zonk.toml";
const HOSTNAME_FILE: &str = "/etc/hostname";
/// The most letters a name, or one part of a longer name, can have on a network.
const LONGEST_PI_NAME: usize = 63;
/// The most letters a whole name with parts can have on a network, such as `zonk-07.home.arpa`.
const LONGEST_HOST_NAME: usize = 253;
/// The last teacher's settings that worked, kept with the projects.
const COPY: &str = "last-settings.toml";

/// Settings for the machine, in `/etc/zonk/zonk.toml`. Each has a default.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Machine {
    /// The port the editor is on.
    pub port: u16,
    /// The network address it listens on. Only this Pi can open the editor unless this is changed,
    /// to `0.0.0.0` for every network it is on.
    pub address: IpAddr,
    /// Other names the network gives this Pi, such as `zonk-07.lan`, that the editor can be
    /// opened at. Its own name and that name with `.local` always work.
    pub names: Vec<String>,
    /// Where projects are kept.
    pub data_folder: PathBuf,
    /// The teacher's folder: its `settings.toml`, module files in `modules`, and pathways in
    /// `pathways`.
    pub teacher_folder: PathBuf,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            port: 80,
            address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            names: Vec::new(),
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
    /// What students type to open the editor. Without one, nobody has to type anything.
    pub class_code: Option<String>,
}

impl Machine {
    /// Reads the settings from a file, or from the usual place. Only the usual file may be
    /// missing. One of the other names that no network could give the Pi is named in the error.
    pub fn read(file: Option<&Path>) -> Result<Self, ZonkError> {
        let path = file.unwrap_or(Path::new(MACHINE_FILE));
        let machine: Self = match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|error| bad(path, &error))?,
            Err(error) if error.kind() == ErrorKind::NotFound && file.is_none() => Self::default(),
            Err(error) => return Err(bad(path, &error)),
        };
        let wrong = machine.names.iter().find(|name| !is_host_name(name));
        match wrong {
            Some(name) => Err(ZonkError::from(ProgramError::BadHostName {
                name: name.clone(),
            })),
            None => Ok(machine),
        }
    }
}

impl Teacher {
    /// Reads the teacher's settings, and who they let in. If they can't be used, the last ones
    /// that could are, along with what is wrong.
    ///
    /// A Pi that never had settings is open to everyone who can reach it. With settings that were
    /// never readable it stays locked, because they may ask for a class code. An empty file counts
    /// as one that can't be read.
    pub fn read(machine: &Machine) -> (Self, Access, Option<ZonkError>) {
        let file = machine.teacher_folder.join("settings.toml");
        let copy = machine.data_folder.join(COPY);
        let text = fs::read_to_string(&file);
        let is_missing = matches!(&text, Err(error) if error.kind() == ErrorKind::NotFound);
        let text = text.map_err(|error| bad(&file, &error));
        let read = text.and_then(|text| {
            // The file the package installs has notes in it. One with nothing in it is a save
            // that was cut short, and may have lost a class code.
            if text.trim().is_empty() {
                return Err(bad(&file, &"the file is empty"));
            }
            let teacher: Self = toml::from_str(&text).map_err(|error| bad(&file, &error))?;
            Ok((text, teacher))
        });
        match read {
            Ok((text, teacher)) => {
                let kept = write_whole(&copy, text.as_bytes(), Readers::Owner);
                let access = teacher.access();
                let kept = kept.err().map(|error| bad(&copy, &error));
                let problem = kept.or_else(|| teacher.checked_name().err());
                (teacher, access, problem)
            }
            Err(error) => {
                let last = fs::read_to_string(&copy);
                let is_new = matches!(&last, Err(error) if error.kind() == ErrorKind::NotFound);
                let last = last
                    .ok()
                    .and_then(|text| toml::from_str::<Self>(&text).ok());
                match last {
                    Some(last) => {
                        let access = last.access();
                        (last, access, Some(error))
                    }
                    None if is_missing && is_new => (Self::default(), Access::Open, None),
                    None => (Self::default(), Access::Locked, Some(error)),
                }
            }
        }
    }

    fn access(&self) -> Access {
        let code = self.class_code.as_deref().map(Code::new);
        code.map_or(Access::Open, Access::Code)
    }

    /// The name that the settings ask for, if any. Only reads, because it is for `zonk set-name`:
    /// the copy that `read` keeps must belong to the service, not to root.
    pub fn wanted_name(machine: &Machine) -> Result<Option<String>, ZonkError> {
        let file = machine.teacher_folder.join("settings.toml");
        match fs::read_to_string(&file) {
            Ok(text) => {
                let teacher: Self = toml::from_str(&text).map_err(|error| bad(&file, &error))?;
                teacher.checked_name()
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(bad(&file, &error)),
        }
    }

    /// The name in the settings, if a network can use it.
    fn checked_name(&self) -> Result<Option<String>, ZonkError> {
        let name = self.name.as_deref().map(str::trim);
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            return Ok(None);
        };
        if is_name_part(name) {
            Ok(Some(name.to_owned()))
        } else {
            Err(ZonkError::from(ProgramError::BadPiName {
                name: name.into(),
            }))
        }
    }

    /// The Pi's name on the network.
    pub fn name(&self) -> String {
        let system = || fs::read_to_string(HOSTNAME_FILE).unwrap_or_default();
        let name = self.checked_name().ok().flatten().unwrap_or_else(system);
        let name = name.trim();
        if name.is_empty() { "zonk" } else { name }.to_owned()
    }
}

/// Whether a network could give a computer this name: parts made of letters, numbers and dashes,
/// with dots between them and perhaps one at the end, like `zonk-07.lan.`.
fn is_host_name(name: &str) -> bool {
    let name = name.strip_suffix('.').unwrap_or(name);
    name.len() <= LONGEST_HOST_NAME && name.split('.').all(is_name_part)
}

/// Whether a network can use this as a name, or as one part of a longer name.
fn is_name_part(part: &str) -> bool {
    !part.is_empty()
        && part.len() <= LONGEST_PI_NAME
        && !part.starts_with('-')
        && !part.ends_with('-')
        && part
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-')
}

/// The teacher's module files, as name and contents, and the ones that can't be read.
pub fn module_files(machine: &Machine) -> (Vec<(String, String)>, Vec<ModuleError>) {
    zonk_modules::module_files_in(&machine.teacher_folder.join("modules"))
}

fn bad(file: &Path, error: &impl ToString) -> ZonkError {
    ZonkError::from(ProgramError::BadSettings {
        file: file.display().to_string(),
        detail: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use zonk_modules::Fault;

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
        fs::write(&file, "port = 8080\naddress = \"0.0.0.0\"\n").unwrap();
        let machine = Machine::read(Some(&file)).unwrap();
        assert_eq!(
            (machine.port, machine.address.to_string().as_str()),
            (8080, "0.0.0.0")
        );
        assert_eq!(machine.data_folder, Path::new("/var/lib/zonk"));
        for mistake in ["prot = 80", "port = 99999", "port ="] {
            fs::write(&file, mistake).unwrap();
            let result = Machine::read(Some(&file));
            assert!(
                matches!(
                    result.map_err(|error| error.downcast_ref::<ProgramError>().cloned()),
                    Err(Some(ProgramError::BadSettings { .. }))
                ),
                "{mistake}"
            );
        }
        assert!(Machine::read(Some(Path::new("no-such-file.toml"))).is_err());
    }

    #[test]
    fn other_names_for_the_pi_are_read_from_the_machine_settings() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("zonk.toml");
        assert_eq!(Machine::default().names, Vec::<String>::new());
        let names = r#"names = ["zonk-07.lan", "Zonk-07.Home.Arpa.", "zonk-07", "192.0.2.7"]"#;
        fs::write(&file, names).unwrap();
        let machine = Machine::read(Some(&file)).unwrap();
        let wanted = ["zonk-07.lan", "Zonk-07.Home.Arpa.", "zonk-07", "192.0.2.7"];
        assert_eq!(machine.names, wanted);
        fs::write(&file, "names = []").unwrap();
        assert_eq!(Machine::read(Some(&file)).unwrap(), Machine::default());
    }

    #[test]
    fn another_name_that_no_network_can_give_is_named_in_the_message() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("zonk.toml");
        let long_part = format!("{}.lan", "x".repeat(64));
        let long = ["zonk"; 51].join(".");
        let bad = [
            "",
            " ",
            ".",
            " zonk-07.lan",
            "zonk 07.lan",
            "zonk_07.lan",
            "zonk-07..lan",
            ".zonk-07.lan",
            "-zonk.lan",
            "zonk-.lan",
            "zonk.-lan",
            "zönk.lan",
            "http://zonk-07.lan",
            "zonk-07.lan:8080",
            "zonk-07.lan/",
            "*.lan",
            &long_part,
            &long,
        ];
        for bad in bad {
            let text = format!("names = [\"zonk-07.lan\", {bad:?}]");
            fs::write(&file, &text).unwrap();
            let error = Machine::read(Some(&file)).unwrap_err();
            let wanted = ProgramError::BadHostName { name: bad.into() };
            assert_eq!(error, ZonkError::from(wanted), "{text}");
            assert!(error.message().contains(&format!("\"{bad}\"")), "{error}");
        }
        // The longest a network allows.
        let longest = [
            "x".repeat(63),
            "y".repeat(63),
            "z".repeat(63),
            "w".repeat(61),
        ]
        .join(".");
        assert_eq!(longest.len(), 253);
        for good in [longest.as_str(), "zonk-07.lan.", "a", "x-1.y-2.z"] {
            let text = format!("names = [{good:?}]");
            fs::write(&file, &text).unwrap();
            assert!(Machine::read(Some(&file)).is_ok(), "{text}");
        }
        fs::write(&file, "names = \"zonk-07.lan\"").unwrap();
        let error = Machine::read(Some(&file)).unwrap_err();
        assert!(matches!(
            error.downcast_ref(),
            Some(ProgramError::BadSettings { .. })
        ));
    }

    #[test]
    fn broken_teacher_settings_leave_the_last_good_ones_in_use() {
        let (_folder, machine) = machine();
        let file = machine.teacher_folder.join("settings.toml");
        fs::write(&file, "name = \"zonk-07\"\nclass_code = \"rocket\"\n").unwrap();
        let (good, access, problem) = Teacher::read(&machine);
        assert_eq!((good.name().as_str(), problem), ("zonk-07", None));
        assert!(access.is_code("rocket"));
        fs::write(&file, "class_code = rocket").unwrap();
        let (last, access, problem) = Teacher::read(&machine);
        assert_eq!(last.name(), "zonk-07");
        assert!(access.is_code("rocket"));
        assert!(matches!(
            problem.as_ref().and_then(ZonkError::downcast_ref),
            Some(ProgramError::BadSettings { .. })
        ));
        // A card that can't be read for once doesn't take the class code away either.
        fs::remove_file(&file).unwrap();
        let (_, access, problem) = Teacher::read(&machine);
        assert!(access.is_code("rocket") && problem.is_some());
        // Taking the line out does.
        fs::write(&file, "name = \"zonk-07\"").unwrap();
        let (_, access, problem) = Teacher::read(&machine);
        assert!(matches!(access, Access::Open) && problem.is_none());
    }

    /// A save that was cut short on the card leaves a file with nothing in it.
    #[test]
    fn an_empty_settings_file_does_not_take_the_class_code_away() {
        let (_folder, machine) = machine();
        let file = machine.teacher_folder.join("settings.toml");
        fs::write(&file, "class_code = \"rocket\"\n").unwrap();
        let (_, access, problem) = Teacher::read(&machine);
        assert!(access.is_code("rocket") && problem.is_none());
        for empty in ["", " \n\t\r\n"] {
            fs::write(&file, empty).unwrap();
            let (_, access, problem) = Teacher::read(&machine);
            assert!(access.is_code("rocket"), "{empty:?}");
            assert!(matches!(
                problem.as_ref().and_then(ZonkError::downcast_ref),
                Some(ProgramError::BadSettings { .. })
            ));
            // The copy that worked is still there for the next start.
            let copy = fs::read_to_string(machine.data_folder.join(COPY)).unwrap();
            assert_eq!(copy, "class_code = \"rocket\"\n");
        }
        // The file as the package installs it has only notes in it, and that isn't empty.
        fs::write(&file, include_str!("../../../packaging/settings.toml")).unwrap();
        let (_, access, problem) = Teacher::read(&machine);
        assert!(matches!(access, Access::Open) && problem.is_none());
    }

    #[test]
    fn an_empty_settings_file_on_a_new_pi_keeps_zonk_locked() {
        let (_folder, machine) = machine();
        fs::write(machine.teacher_folder.join("settings.toml"), "").unwrap();
        let (_, access, problem) = Teacher::read(&machine);
        assert!(access.is_locked() && problem.is_some());
    }

    #[test]
    fn the_copy_of_the_settings_is_only_for_zonk_to_read() {
        use std::os::unix::fs::PermissionsExt;
        let (_folder, machine) = machine();
        let file = machine.teacher_folder.join("settings.toml");
        fs::write(&file, "class_code = \"rocket\"\n").unwrap();
        // An older copy that anyone could read.
        let copy = machine.data_folder.join(COPY);
        fs::write(&copy, "").unwrap();
        fs::set_permissions(&copy, fs::Permissions::from_mode(0o644)).unwrap();
        let (_, _, problem) = Teacher::read(&machine);
        assert_eq!(problem, None);
        let mode = fs::metadata(&copy).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(
            fs::read_to_string(&copy).unwrap(),
            "class_code = \"rocket\"\n"
        );
    }

    #[test]
    fn without_settings_there_is_no_class_code() {
        let (_folder, machine) = machine();
        let (teacher, access, problem) = Teacher::read(&machine);
        assert!(teacher == Teacher::default() && matches!(access, Access::Open));
        assert_eq!(problem, None);
    }

    #[test]
    fn settings_that_were_never_readable_keep_zonk_locked() {
        let (_folder, machine) = machine();
        let file = machine.teacher_folder.join("settings.toml");
        fs::write(&file, "class_code = rocket").unwrap();
        let (_, access, problem) = Teacher::read(&machine);
        assert!(access.is_locked() && problem.is_some());
        fs::remove_file(&file).unwrap();
        fs::write(machine.data_folder.join(COPY), "not = [toml").unwrap();
        let (_, access, problem) = Teacher::read(&machine);
        assert!(access.is_locked() && problem.is_some());
    }

    /// The files that the package installs, as they are and with every example switched on.
    #[test]
    fn the_settings_files_in_the_package_work() {
        let examples = |text: &str| {
            let lines = text.lines().map(|line| match line.strip_prefix('#') {
                Some(setting) if setting.contains(" = ") && !setting.starts_with(' ') => setting,
                _ => line,
            });
            lines.collect::<Vec<_>>().join("\n")
        };
        let text = include_str!("../../../packaging/zonk.toml");
        assert_eq!(toml::from_str::<Machine>(text).unwrap(), Machine::default());
        let on_network = Machine {
            address: IpAddr::from([0, 0, 0, 0]),
            names: vec!["zonk-07.lan".into()],
            ..Machine::default()
        };
        let machine: Machine = toml::from_str(&examples(text)).unwrap();
        assert_eq!(machine, on_network);
        let text = include_str!("../../../packaging/settings.toml");
        assert!(toml::from_str::<Teacher>(text).unwrap() == Teacher::default());
        let teacher: Teacher = toml::from_str(&examples(text)).unwrap();
        assert_eq!(teacher.checked_name(), Ok(Some("zonk-07".into())));
        assert!(teacher.access().is_code("rocket"));
    }

    #[test]
    fn only_this_pi_can_open_the_editor_unless_settings_say_so() {
        assert!(Machine::default().address.is_loopback());
    }

    #[test]
    fn a_pi_always_has_a_name() {
        assert!(!Teacher::default().name().is_empty());
        let named = |name: &str| Teacher {
            name: Some(name.into()),
            class_code: None,
        };
        assert_eq!(named(" zonk-07\n").name(), "zonk-07");
        assert_eq!(named("  ").name(), Teacher::default().name());
    }

    #[test]
    fn a_name_that_no_network_can_use_is_explained() {
        let (_folder, machine) = machine();
        let file = machine.teacher_folder.join("settings.toml");
        assert_eq!(Teacher::wanted_name(&machine), Ok(None));
        let long = "x".repeat(64);
        for bad in ["Ms. Lee", "zonk_07", "-zonk", "zonk-", "zönk", &long] {
            fs::write(&file, format!("name = \"{bad}\"")).unwrap();
            let wrong = ZonkError::from(ProgramError::BadPiName { name: bad.into() });
            assert_eq!(Teacher::wanted_name(&machine), Err(wrong.clone()));
            let (teacher, _, problem) = Teacher::read(&machine);
            assert_eq!(problem, Some(wrong));
            assert_eq!(teacher.name(), Teacher::default().name());
        }
        fs::write(&file, "name = \" Zonk-07 \"").unwrap();
        assert_eq!(Teacher::wanted_name(&machine), Ok(Some("Zonk-07".into())));
        fs::write(&file, "class_code = \"x\"").unwrap();
        assert_eq!(Teacher::wanted_name(&machine), Ok(None));
        fs::write(&file, "name = zonk").unwrap();
        assert!(Teacher::wanted_name(&machine).is_err());
    }

    #[test]
    fn module_files_come_from_the_modules_folder_on_the_card() {
        let (_folder, machine) = machine();
        let folder = machine.teacher_folder.join("modules");
        fs::write(folder.join("a.toml"), "a").unwrap();
        fs::write(folder.join("b.toml"), [0xff, 0xfe]).unwrap();
        let (files, problems) = module_files(&machine);
        assert_eq!(files, [("a.toml".to_owned(), "a".to_owned())]);
        assert!(
            matches!(&problems[..], [ModuleError { file, fault: Fault::Unreadable(_) }] if file == "b.toml"),
            "{problems:?}"
        );
    }
}
