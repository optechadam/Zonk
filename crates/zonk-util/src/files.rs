//! Writes files so that a power cut never leaves half a file.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

/// Who may read a file that Zonk writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readers {
    /// Only the user that wrote it, for secrets and settings with a class code in them.
    Owner,
    /// Everyone on the Pi. Only the user that wrote it may change it.
    Everyone,
}

impl Readers {
    /// Lets only these readers read the file. Only Linux and other Unix systems have these
    /// modes; on Windows a file stays as the system makes it.
    #[cfg(unix)]
    fn set(self, file: &File) -> io::Result<()> {
        use std::{fs::Permissions, os::unix::fs::PermissionsExt};

        let mode = match self {
            Self::Owner => 0o600,
            Self::Everyone => 0o644,
        };
        file.set_permissions(Permissions::from_mode(mode))
    }

    #[cfg(not(unix))]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the same as on Unix, where it can fail"
    )]
    fn set(self, _file: &File) -> io::Result<()> {
        Ok(())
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
        readers.set(&file)?;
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

/// Makes renames and new files in a folder certain to last through a power cut.
///
/// # Errors
///
/// The error from the system, if the folder couldn't be opened or written.
pub fn sync_folder(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return File::open(folder)?.sync_all();
    // Windows can't open a folder to write it, and makes a rename last by itself.
    #[cfg(not(unix))]
    return fs::metadata(folder).map(|_found| ());
}

/// Makes a folder, and syncs the folder it is in, so the new one lasts through a power cut.
///
/// # Errors
///
/// The error from the system: the folder is already there, the folder it would be in is missing,
/// or it couldn't be synced.
pub fn make_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir(folder)?;
    folder.parent().map_or(Ok(()), sync_folder)
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::{fs::Permissions, os::unix::fs::PermissionsExt};

    use super::*;

    #[cfg(unix)]
    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|item| item.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn a_write_replaces_the_whole_file_and_leaves_nothing_behind() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("project.json");
        write_whole(&path, b"a long first version", Readers::Everyone).unwrap();
        write_whole(&path, b"short", Readers::Everyone).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "short");
        assert_eq!(names(folder.path()), ["project.json"]);
        #[cfg(unix)]
        assert_eq!(mode(&path), 0o644);
    }

    #[test]
    fn a_write_that_fails_keeps_the_old_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("project.json");
        write_whole(&path, b"old", Readers::Everyone).unwrap();
        // A folder is in the way of the new file.
        fs::create_dir(folder.path().join("project.json.new")).unwrap();
        assert!(write_whole(&path, b"new", Readers::Everyone).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    }

    #[test]
    fn a_write_into_a_missing_folder_fails_and_leaves_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("none").join("file");
        assert!(write_whole(&path, b"new", Readers::Everyone).is_err());
        assert!(names(folder.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_for_its_owner_stays_theirs_even_if_others_could_read_it_before() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("secret");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
        write_whole(&path, b"new", Readers::Owner).unwrap();
        let written = fs::read_to_string(&path).unwrap();
        assert_eq!((written.as_str(), mode(&path)), ("new", 0o600));
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_left_from_before_lets_nobody_else_read_the_next_one() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("secret");
        // As if the Pi lost power halfway through an earlier write.
        let left = folder.path().join("secret.new");
        fs::write(&left, "half").unwrap();
        fs::set_permissions(&left, Permissions::from_mode(0o666)).unwrap();
        write_whole(&path, b"whole", Readers::Owner).unwrap();
        let written = fs::read_to_string(&path).unwrap();
        assert_eq!((written.as_str(), mode(&path)), ("whole", 0o600));
        assert_eq!(names(folder.path()), ["secret"]);
    }

    #[test]
    fn a_folder_is_made_where_there_is_room_for_it() {
        let folder = tempfile::tempdir().unwrap();
        let made = folder.path().join("project");
        make_folder(&made).unwrap();
        assert!(made.is_dir());
        // A folder that is already there is refused, so two projects can't share one.
        let again = make_folder(&made).unwrap_err();
        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        // One inside a folder that is missing fails and leaves nothing.
        let nowhere = folder.path().join("none").join("project");
        assert_eq!(
            make_folder(&nowhere).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        assert!(!folder.path().join("none").exists());
    }

    #[test]
    fn a_folder_can_be_synced_but_a_missing_one_cannot() {
        let folder = tempfile::tempdir().unwrap();
        assert!(sync_folder(folder.path()).is_ok());
        assert!(sync_folder(&folder.path().join("none")).is_err());
    }
}
