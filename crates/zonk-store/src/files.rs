//! Reads and writes files so that a power cut never leaves half a file.

use std::{
    ffi::OsString,
    fs::{self, File, Permissions},
    io::{self, ErrorKind, Write},
    os::unix::fs::PermissionsExt,
    path::Path,
};

use zonk_errors::ZonkError;

/// Who may read a file that Zonk writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readers {
    /// Only the user that wrote it, for secrets and settings with a class code in them.
    Owner,
    /// Everyone on the Pi. Only the user that wrote it may change it.
    Everyone,
}

impl Readers {
    const fn mode(self) -> u32 {
        match self {
            Self::Owner => 0o600,
            Self::Everyone => 0o644,
        }
    }
}

/// Writes a whole file, or leaves the old one as it was, even through a power cut.
///
/// The file is written beside the old one, then put in its place, so it can't be in a
/// folder such as `/proc` where files can't be made.
///
/// # Errors
///
/// The error from the system, if the file couldn't be written or put in place.
pub fn write_whole(path: &Path, bytes: &[u8], readers: Readers) -> io::Result<()> {
    let mut name = path.file_name().map(OsString::from).unwrap_or_default();
    name.push(".new");
    let new = path.with_file_name(name);
    let done = (|| {
        let mut file = File::create(&new)?;
        // Set every time, because a new file left from before may let others read it.
        file.set_permissions(Permissions::from_mode(readers.mode()))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&new, path)?;
        // The new name is only certain to survive a power cut once the folder is written too.
        path.parent().map_or(Ok(()), sync_folder)
    })();
    done.inspect_err(|_| {
        // What is left of the new file only takes up space.
        fs::remove_file(&new).unwrap_or_default();
    })
}

/// [`write_whole`] for the store's own files, with a full card told apart.
pub(crate) fn write_text(path: &Path, text: &str) -> Result<(), ZonkError> {
    write_whole(path, text.as_bytes(), Readers::Everyone).map_err(|error| failed(path, &error))
}

/// Makes renames and new files in a folder certain to last.
pub(crate) fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

pub(crate) fn read(path: &Path) -> Result<String, ZonkError> {
    fs::read_to_string(path).map_err(|error| failed(path, &error))
}

/// The names in a folder, in order. A folder that isn't there has none.
pub(crate) fn names_in(folder: &Path) -> Result<Vec<String>, ZonkError> {
    let found = match fs::read_dir(folder) {
        Ok(found) => found,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(failed(folder, &error)),
    };
    let mut names = Vec::new();
    for item in found {
        let item = item.map_err(|error| failed(folder, &error))?;
        names.extend(item.file_name().into_string().ok());
    }
    names.sort_unstable();
    Ok(names)
}

pub(crate) fn failed(path: &Path, error: &io::Error) -> ZonkError {
    let detail = format!("{}: {error}", path.display());
    match error.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ZonkError::StorageFull { detail },
        _ => ZonkError::StorageFailed { detail },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_write_replaces_the_whole_file_and_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("project.json");
        write_text(&path, "a long first version").unwrap();
        write_text(&path, "short").unwrap();
        assert_eq!(read(&path).unwrap(), "short");
        assert_eq!(names_in(folder.path()).unwrap(), ["project.json"]);
        assert_eq!(mode(&path), 0o644);
    }

    #[test]
    fn a_write_that_fails_keeps_the_old_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("project.json");
        write_text(&path, "old").unwrap();
        // A folder is in the way of the new file.
        fs::create_dir(folder.path().join("project.json.new")).unwrap();
        let result = write_text(&path, "new");
        assert!(matches!(result, Err(ZonkError::StorageFailed { .. })));
        assert_eq!(read(&path).unwrap(), "old");
    }

    #[test]
    fn a_file_for_its_owner_stays_theirs_even_if_others_could_read_it_before() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("secret");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
        write_whole(&path, b"new", Readers::Owner).unwrap();
        assert_eq!((read(&path).unwrap().as_str(), mode(&path)), ("new", 0o600));
    }

    #[test]
    fn a_new_file_left_from_before_lets_nobody_else_read_the_next_one() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("secret");
        // As if the Pi lost power halfway through an earlier write.
        let left = folder.path().join("secret.new");
        fs::write(&left, "half").unwrap();
        fs::set_permissions(&left, Permissions::from_mode(0o666)).unwrap();
        write_whole(&path, b"whole", Readers::Owner).unwrap();
        assert_eq!(
            (read(&path).unwrap().as_str(), mode(&path)),
            ("whole", 0o600)
        );
        assert_eq!(names_in(folder.path()).unwrap(), ["secret"]);
    }

    #[test]
    fn a_full_card_has_its_own_message() {
        let full = failed(Path::new("x"), &ErrorKind::StorageFull.into());
        assert!(matches!(full, ZonkError::StorageFull { .. }));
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
