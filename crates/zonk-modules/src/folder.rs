//! Reads the module files in a folder, such as the teacher's `zonk/modules/` on the SD card.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{Fault, ModuleError};

/// The module files in a folder, as name and contents, and the ones that can't be read. No
/// folder is no files.
#[must_use]
pub fn module_files_in(folder: &Path) -> (Vec<(String, String)>, Vec<ModuleError>) {
    let (mut files, mut problems) = (Vec::new(), Vec::new());
    let unreadable = |error: &std::io::Error| ModuleError {
        file: "modules".into(),
        fault: Fault::Unreadable(format!("{}: {error}", folder.display())),
    };
    let mut paths: Vec<PathBuf> = match fs::read_dir(folder) {
        Ok(found) => found
            .filter_map(|file| match file {
                Ok(file) => Some(file.path()),
                Err(error) => {
                    problems.push(unreadable(&error));
                    None
                }
            })
            .collect(),
        // Most Pis have no extra modules.
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            problems.push(unreadable(&error));
            Vec::new()
        }
    };
    paths.retain(|path| path.extension().is_some_and(|end| end == "toml"));
    paths.sort_unstable();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match fs::read_to_string(&path) {
            Ok(text) => files.push((name.into_owned(), text)),
            Err(error) => problems.push(ModuleError {
                file: name.into_owned(),
                fault: Fault::Unreadable(error.to_string()),
            }),
        }
    }
    (files, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty modules folder, inside a folder that goes away when the test ends.
    fn modules() -> (tempfile::TempDir, PathBuf) {
        let top = tempfile::tempdir().unwrap();
        let folder = top.path().join("modules");
        fs::create_dir(&folder).unwrap();
        (top, folder)
    }

    #[test]
    fn module_files_come_in_order_and_other_files_are_ignored() {
        let (_top, folder) = modules();
        for file in ["b.toml", "a.toml", "notes.txt"] {
            fs::write(folder.join(file), file).unwrap();
        }
        fs::write(folder.join("c.toml"), [0xff, 0xfe]).unwrap();
        let (files, problems) = module_files_in(&folder);
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["a.toml", "b.toml"]);
        assert!(
            matches!(&problems[..], [ModuleError { file, fault: Fault::Unreadable(_) }] if file == "c.toml"),
            "{problems:?}"
        );
        assert_eq!(
            module_files_in(Path::new("/nowhere")),
            (Vec::new(), Vec::new())
        );
    }

    #[test]
    fn a_modules_folder_that_cant_be_read_is_a_problem_not_nothing() {
        let (_top, folder) = modules();
        fs::remove_dir(&folder).unwrap();
        fs::write(&folder, "not a folder").unwrap();
        let (files, problems) = module_files_in(&folder);
        assert!(files.is_empty());
        let [
            ModuleError {
                file,
                fault: Fault::Unreadable(detail),
            },
        ] = &problems[..]
        else {
            panic!("{problems:?}");
        };
        assert_eq!(file, "modules");
        assert!(detail.contains("modules"), "{detail}");
    }
}
