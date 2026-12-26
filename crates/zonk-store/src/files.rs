//! Reads and writes the store's files, with the system's errors turned into Zonk's.

use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
};

use zonk_util::files::{Readers, write_whole};

use crate::StoreError;

/// [`write_whole`] for the store's own files, with a full card told apart.
pub(crate) fn write_text(path: &Path, text: &str) -> Result<(), StoreError> {
    write_whole(path, text.as_bytes(), Readers::Everyone).map_err(|error| failed(path, error))
}

pub(crate) fn read(path: &Path) -> Result<String, StoreError> {
    fs::read_to_string(path).map_err(|error| failed(path, error))
}

/// A file's text, or `None` if there is no such file.
pub(crate) fn read_if_there(path: &Path) -> Result<Option<String>, StoreError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(failed(path, error)),
    }
}

/// The names in a folder, in order. A folder that isn't there has none.
pub(crate) fn names_in(folder: &Path) -> Result<Vec<String>, StoreError> {
    let found = match fs::read_dir(folder) {
        Ok(found) => found,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failed(folder, error)),
    };
    let mut names = Vec::new();
    for item in found {
        let item = item.map_err(|error| failed(folder, error))?;
        names.extend(item.file_name().into_string().ok());
    }
    names.sort_unstable();
    Ok(names)
}

pub(crate) fn failed(path: &Path, error: io::Error) -> StoreError {
    StoreError::failed(path.display(), error)
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_write_replaces_the_whole_file_for_everyone_to_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("project.json");
        write_text(&path, "a long first version").unwrap();
        write_text(&path, "short").unwrap();
        assert_eq!(read(&path).unwrap(), "short");
        assert_eq!(names_in(folder.path()).unwrap(), ["project.json"]);
        #[cfg(unix)]
        {
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o644);
        }
    }

    #[test]
    fn a_write_that_fails_keeps_the_old_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("project.json");
        write_text(&path, "old").unwrap();
        // A folder is in the way of the new file.
        fs::create_dir(folder.path().join("project.json.new")).unwrap();
        let error = write_text(&path, "new").unwrap_err();
        assert!(matches!(error, StoreError::StorageFailed { .. }));
        assert_eq!(read(&path).unwrap(), "old");
        // The log says which file and what the system said, and the cause is kept.
        let text = error.to_string();
        let what = format!(
            "storage_failed what={:?} cause=[",
            path.display().to_string()
        );
        assert!(text.starts_with(&what), "{text}");
        assert!(text.contains("(os error"), "{text}");
        let cause = std::error::Error::source(&error);
        assert!(
            cause.is_some_and(|cause| cause.is::<io::Error>()),
            "{cause:?}"
        );
    }

    #[test]
    fn a_missing_folder_is_empty_and_a_file_is_not_a_folder() {
        let folder = tempfile::tempdir().unwrap();
        assert!(names_in(&folder.path().join("none")).unwrap().is_empty());
        let file = folder.path().join("file");
        write_text(&file, "").unwrap();
        assert!(names_in(&file).is_err());
        assert!(read(&folder.path().join("none")).is_err());
    }
}
