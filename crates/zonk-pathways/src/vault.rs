//! Reads teachers' pathways from a folder, such as `zonk/pathways/` on the SD card: each
//! `.zip`, and each folder, is one Obsidian vault. Only its notes and pictures are read, within
//! the limits in `docs/pathways.md`, and a zip is read in memory, never unpacked onto the card.
//! Nothing here needs a Pi, so a teacher's own computer can check a pathway the same way.

use std::{
    fs,
    io::{Cursor, ErrorKind, Read},
    path::Path,
};

use zip::ZipArchive;
use zonk_board::Sockets;
use zonk_errors::{ZonkError, words};
use zonk_modules::{ModuleError, Modules};

use crate::{
    PathwayError,
    pathway::{PathwayFault, PathwayFiles, is_project, picture_type, read_pathway},
};

const MEGABYTE: u64 = 1024 * 1024;
/// The biggest zip, in megabytes.
const ZIP_MOST: u64 = 20;
/// The most a zip or folder can hold, in megabytes.
const HELD_MOST: u64 = 50;
/// The most files a zip or folder can hold.
const FILES_MOST: usize = 500;
/// The folder that macOS adds to zips it makes, which holds nothing of the vault.
const MAC_EXTRAS: &str = "__MACOSX";

/// Every pathway in `folder` that could be read, and why the others couldn't. No folder is
/// normal, and no problem.
pub fn read_pathways_in(folder: &Path) -> (Vec<PathwayFiles>, Vec<ZonkError>) {
    let unreadable = |error: &std::io::Error| {
        ZonkError::from(PathwayError::FolderUnreadable {
            folder: folder.display().to_string(),
            detail: error.to_string(),
        })
    };
    let (mut pathways, mut problems) = (Vec::new(), Vec::new());
    let mut entries = match fs::read_dir(folder) {
        Ok(found) => found
            .filter_map(|entry| {
                entry
                    .map_err(|error| problems.push(unreadable(&error)))
                    .ok()
            })
            .collect::<Vec<_>>(),
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Err(error) => return (Vec::new(), vec![unreadable(&error)]),
    };
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Hidden files, such as the `._` files that macOS leaves on the card, are never pathways.
        if name.starts_with('.') {
            continue;
        }
        let Some(id) = pathway_id(&name, entry.file_type().is_ok_and(|kind| kind.is_dir())) else {
            continue;
        };
        match read_pathway_at(&entry.path(), &id) {
            Ok(Some(files)) => pathways.push(files),
            Ok(None) => {}
            Err(fault) => problems.push(PathwayError::Unreadable { pathway: id, fault }.into()),
        }
    }
    (pathways, problems)
}

/// A pathway's ID: a folder's name, or a zip's name without `.zip`. Other files have none.
pub fn pathway_id(name: &str, folder: bool) -> Option<String> {
    if folder {
        return Some(name.to_owned());
    }
    let cut = name.len().checked_sub(4)?;
    let (stem, end) = (name.get(..cut)?, name.get(cut..)?);
    (end.eq_ignore_ascii_case(".zip") && !stem.is_empty()).then(|| stem.to_owned())
}

/// Reads the pathway at `path`, a zip or a folder, with this ID. Gives nothing for a file that
/// isn't a zip.
///
/// # Errors
///
/// Why the pathway can't be read.
pub fn read_pathway_at(path: &Path, id: &str) -> Result<Option<PathwayFiles>, PathwayFault> {
    let kind = fs::symlink_metadata(path).map_err(|error| PathwayFault::Unreadable {
        file: id.to_owned(),
        detail: error.to_string(),
    })?;
    let (notes, pictures, projects) = if kind.is_symlink() {
        return Err(PathwayFault::Link {
            name: id.to_owned(),
        });
    } else if kind.is_dir() {
        read_folder(path)?
    } else if path
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("zip"))
    {
        read_zip(path, id, kind.len())?
    } else {
        return Ok(None);
    };
    Ok(Some(PathwayFiles {
        id: id.to_owned(),
        notes,
        pictures,
        projects,
    }))
}

/// What checking the pathway at `path`, a zip or a folder, finds: a line for each problem, by
/// file and line, and how many there are. Its samples are read with the built-in modules, the
/// module files given and `sockets`. A module file in `unreadable`, or with a mistake, is a
/// problem too. A pathway with nothing wrong gets one line that says how much it has. Nothing
/// for a path that isn't a pathway.
#[must_use]
pub fn check_pathway(
    path: &Path,
    module_files: &[(String, String)],
    unreadable: &[ModuleError],
    sockets: &Sockets,
) -> Option<(Vec<String>, usize)> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let id = pathway_id(&name, path.is_dir())?;
    let modules = Modules::read(module_files, sockets);
    let mut lines: Vec<String> = unreadable
        .iter()
        .chain(modules.problems())
        .map(|problem| format!("{}: {}", problem.file, problem.fault))
        .collect();
    match read_pathway_at(path, &id) {
        Ok(None) => return None,
        Ok(Some(files)) => match read_pathway(&files, &modules, sockets) {
            Ok((pathway, notes)) => {
                lines.extend(notes.iter().map(ToString::to_string));
                if lines.is_empty() {
                    let lessons = pathway.tabs.iter().map(|tab| tab.lessons.len()).sum();
                    return Some((vec![words::pathway_fine(pathway.tabs.len(), lessons)], 0));
                }
            }
            Err(fault) => lines.push(words::pathway_unreadable(&fault.to_string())),
        },
        Err(fault) => lines.push(words::pathway_unreadable(&fault.to_string())),
    }
    let problems = lines.len();
    Some((lines, problems))
}

/// Whether a name in the vault is left out: hidden folders and files, such as `.obsidian/` and
/// `.trash/`, and what macOS adds to zips.
fn left_out(parts: &[&str]) -> bool {
    parts
        .iter()
        .any(|part| part.starts_with('.') || *part == MAC_EXTRAS)
}

/// Whether a file in the vault is a note.
fn is_note(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("md"))
}

/// A vault's notes, by path and text, its pictures, by path and contents, and its starter
/// projects, by path and text.
type Vault = (
    Vec<(String, String)>,
    Vec<(String, Vec<u8>)>,
    Vec<(String, String)>,
);

/// What is held so far, to stop at the limits.
#[derive(Default)]
struct Held {
    files: usize,
    bytes: u64,
}

impl Held {
    /// Counts one more file of this size.
    fn add(&mut self, bytes: u64) -> Result<(), PathwayFault> {
        self.files += 1;
        self.bytes = self.bytes.saturating_add(bytes);
        if self.files > FILES_MOST {
            return Err(PathwayFault::TooManyFiles { most: FILES_MOST });
        }
        if self.bytes > HELD_MOST * MEGABYTE {
            return Err(PathwayFault::TooMuch {
                megabytes: HELD_MOST,
            });
        }
        Ok(())
    }
}

/// The notes, pictures and starter projects in a folder and the folders in it, by path from the
/// folder.
fn read_folder(top: &Path) -> Result<Vault, PathwayFault> {
    let (mut notes, mut pictures, mut projects) = (Vec::new(), Vec::new(), Vec::new());
    let mut held = Held::default();
    let mut waiting = vec![String::new()];
    while let Some(inside) = waiting.pop() {
        let unreadable = |error: std::io::Error| PathwayFault::Unreadable {
            file: if inside.is_empty() {
                "the pathway's folder".into()
            } else {
                inside.clone()
            },
            detail: error.to_string(),
        };
        let mut entries = fs::read_dir(top.join(&inside))
            .map_err(unreadable)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(unreadable)?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if inside.is_empty() {
                name.clone()
            } else {
                format!("{inside}/{name}")
            };
            if left_out(&[&name]) {
                continue;
            }
            let unreadable = |error: std::io::Error| PathwayFault::Unreadable {
                file: path.clone(),
                detail: error.to_string(),
            };
            let kind = entry.metadata().map_err(unreadable)?;
            if kind.is_symlink() {
                return Err(PathwayFault::Link { name: path });
            } else if kind.is_dir() {
                waiting.push(path);
            } else {
                held.add(kind.len())?;
                if is_note(&name) {
                    let text = fs::read_to_string(top.join(&path)).map_err(unreadable)?;
                    notes.push((path, text));
                } else if is_project(&name) {
                    // One that isn't text is named as a problem by the lesson that starts
                    // from it, and doesn't stop the pathway.
                    let bytes = fs::read(top.join(&path)).map_err(unreadable)?;
                    projects.push((path, String::from_utf8_lossy(&bytes).into_owned()));
                } else if picture_type(&name).is_some() {
                    let bytes = fs::read(top.join(&path)).map_err(unreadable)?;
                    pictures.push((path, bytes));
                }
            }
        }
    }
    notes.sort();
    pictures.sort();
    projects.sort();
    Ok((notes, pictures, projects))
}

/// The parts of a name in a zip, or why it can't be in a vault: it starts at the root, or climbs
/// out with `..`.
fn parts_of(name: &str) -> Result<Vec<&str>, PathwayFault> {
    let climbs = || PathwayFault::ClimbsOut {
        name: name.to_owned(),
    };
    let rooted = name.starts_with(['/', '\\'])
        || name
            .split(['/', '\\'])
            .next()
            .is_some_and(|first| first.contains(':'));
    if rooted {
        return Err(climbs());
    }
    let parts: Vec<&str> = name
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.contains(&"..") {
        return Err(climbs());
    }
    Ok(parts)
}

/// The notes, pictures and starter projects in a zip, by path in the vault. When everything is in one folder, that
/// folder is the vault.
fn read_zip(path: &Path, id: &str, size: u64) -> Result<Vault, PathwayFault> {
    if size > ZIP_MOST * MEGABYTE {
        return Err(PathwayFault::ZipTooBig {
            megabytes: ZIP_MOST,
        });
    }
    let bytes = fs::read(path).map_err(|error| PathwayFault::Unreadable {
        file: format!("{id}.zip"),
        detail: error.to_string(),
    })?;
    let not_zip = |error: zip::result::ZipError| PathwayFault::NotZip {
        detail: error.to_string(),
    };
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(not_zip)?;
    // First, every name and size, without unpacking anything.
    let mut held = Held::default();
    let mut wanted: Vec<(usize, Vec<String>)> = Vec::new();
    for index in 0..zip.len() {
        let file = zip.by_index_raw(index).map_err(not_zip)?;
        let name = file.name().map_err(not_zip)?.into_owned();
        let parts = parts_of(&name)?;
        if left_out(&parts) || file.is_dir() {
            continue;
        }
        if file.is_symlink() {
            return Err(PathwayFault::Link { name });
        }
        held.add(file.size())?;
        wanted.push((index, parts.into_iter().map(str::to_owned).collect()));
    }
    let first = wanted.first().and_then(|(_, parts)| parts.first()).cloned();
    let wrapped = first.filter(|top| {
        wanted
            .iter()
            .all(|(_, parts)| parts.len() > 1 && parts.first() == Some(top))
    });
    // Then each note, picture and starter project. The zip reader stops any file that grows past the size the
    // zip gives for it, so the sizes counted above are what is unpacked.
    let (mut notes, mut pictures, mut projects) = (Vec::new(), Vec::new(), Vec::new());
    for (index, parts) in wanted {
        let parts = parts
            .get(usize::from(wrapped.is_some())..)
            .unwrap_or_default();
        let path = parts.join("/");
        let (note, project) = (is_note(&path), is_project(&path));
        if !note && !project && picture_type(&path).is_none() {
            continue;
        }
        let unreadable = |detail: String| PathwayFault::Unreadable {
            file: path.clone(),
            detail,
        };
        let mut file = zip
            .by_index(index)
            .map_err(|error| unreadable(error.to_string()))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|error| unreadable(error.to_string()))?;
        if note {
            let text = String::from_utf8(bytes)
                .map_err(|_not_text| unreadable("it isn't plain text".into()))?;
            notes.push((path, text));
        } else if project {
            projects.push((path, String::from_utf8_lossy(&bytes).into_owned()));
        } else {
            pictures.push((path, bytes));
        }
    }
    notes.sort();
    pictures.sort();
    projects.sort();
    Ok((notes, pictures, projects))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

    use std::path::PathBuf;

    use super::*;

    /// A folder for pathways, inside a folder that goes away when the test ends.
    fn card() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let pathways = folder.path().join("pathways");
        fs::create_dir_all(&pathways).unwrap();
        (folder, pathways)
    }

    /// A zip with these files, deflated, by name and contents.
    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, bytes) in files {
            if name.ends_with('/') {
                out.add_directory(*name, options).unwrap();
            } else {
                out.start_file(*name, options).unwrap();
                out.write_all(bytes).unwrap();
            }
        }
        out.finish().unwrap().into_inner()
    }

    const ABOUT: &[u8] = b"---\ntitle: Week\n---\n";

    fn names(files: &PathwayFiles) -> Vec<&str> {
        files.notes.iter().map(|(path, _)| path.as_str()).collect()
    }

    /// The pathways read, and each problem's log text.
    fn read(card: &Path) -> (Vec<PathwayFiles>, Vec<String>) {
        let (files, problems) = read_pathways_in(card);
        (files, problems.iter().map(ToString::to_string).collect())
    }

    #[test]
    fn without_a_pathways_folder_there_are_none_and_no_problem() {
        let (_folder, card) = card();
        fs::remove_dir(&card).unwrap();
        assert_eq!(read(&card), (Vec::new(), Vec::new()));
        let (_empty, card) = self::card();
        assert_eq!(read(&card), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_zip_and_a_folder_are_each_a_pathway_and_other_files_are_left_out() {
        let (_folder, card) = card();
        let folder = card.clone();
        let week = zip(&[
            ("Pathway.md", ABOUT),
            ("Day/", b""),
            ("Day/Lesson.md", b"Words."),
            ("Day/door.png", b"picture"),
            ("Day/Start.json", br#"{"blocks":{}}"#),
            ("Day/film.gif", b"GIF89a"),
            (".obsidian/workspace.md", b"never"),
            (".trash/old.md", b"never"),
            ("__MACOSX/Day/._Lesson.md", b"never"),
        ]);
        fs::write(folder.join("B week.ZIP"), week).unwrap();
        fs::create_dir_all(folder.join("A day/Tab/.obsidian")).unwrap();
        fs::write(folder.join("A day/Pathway.md"), ABOUT).unwrap();
        fs::write(folder.join("A day/Tab/One.md"), "One.").unwrap();
        fs::write(folder.join("A day/Tab/notes.txt"), "Not a note.").unwrap();
        fs::write(folder.join("A day/Tab/wiring.SVG"), "<svg/>").unwrap();
        fs::write(folder.join("A day/Tab/Blink.JSON"), "{}").unwrap();
        // One that isn't text is still given, for its lesson to say it can't be used.
        fs::write(folder.join("A day/Tab/Odd.json"), [0xff, 0xfe]).unwrap();
        fs::write(folder.join("A day/Tab/film.gif"), "GIF89a").unwrap();
        fs::write(folder.join("A day/Tab/.obsidian/app.md"), "never").unwrap();
        fs::write(folder.join("readme.txt"), "Not a pathway.").unwrap();
        fs::write(folder.join("._B week.zip"), "macOS extras").unwrap();
        fs::write(folder.join(".zip"), "no name").unwrap();
        let (files, problems) = read(&card);
        assert_eq!(problems, Vec::<String>::new());
        let ids: Vec<&str> = files.iter().map(|files| files.id.as_str()).collect();
        assert_eq!(ids, ["A day", "B week"]);
        assert_eq!(names(&files[0]), ["Pathway.md", "Tab/One.md"]);
        assert_eq!(files[0].notes[1].1, "One.");
        let projects = |files: &PathwayFiles| -> Vec<(String, String)> { files.projects.clone() };
        assert_eq!(
            projects(&files[0]),
            [
                ("Tab/Blink.JSON".to_owned(), "{}".to_owned()),
                ("Tab/Odd.json".to_owned(), "\u{fffd}\u{fffd}".to_owned()),
            ]
        );
        assert_eq!(
            projects(&files[1]),
            [("Day/Start.json".to_owned(), r#"{"blocks":{}}"#.to_owned())]
        );
        assert_eq!(names(&files[1]), ["Day/Lesson.md", "Pathway.md"]);
        assert_eq!(files[1].notes[0].1, "Words.");
        assert_eq!(
            files[1].pictures,
            [("Day/door.png".to_owned(), b"picture".to_vec())]
        );
        assert_eq!(
            files[0].pictures,
            [("Tab/wiring.SVG".to_owned(), b"<svg/>".to_vec())]
        );
    }

    #[test]
    fn a_vault_zipped_inside_its_folder_is_read_from_that_folder() {
        let (_folder, card) = card();
        let wrapped = zip(&[
            ("Week/", b""),
            ("Week/Pathway.md", ABOUT),
            ("Week/Day/Lesson.md", b"Words."),
            ("__MACOSX/Week/._Pathway.md", b"never"),
        ]);
        fs::write(card.join("Week.zip"), wrapped).unwrap();
        let (files, _) = read(&card);
        assert_eq!(names(&files[0]), ["Day/Lesson.md", "Pathway.md"]);
        // Notes at the top keep the zip as the vault.
        let open = zip(&[("Pathway.md", ABOUT), ("Day/Lesson.md", b"Words.")]);
        fs::write(card.join("Week.zip"), open).unwrap();
        let (files, _) = read(&card);
        assert_eq!(names(&files[0]), ["Day/Lesson.md", "Pathway.md"]);
    }

    /// The fault for the only pathway, `Week.zip` with these files.
    fn zip_fault(files: &[(&str, &[u8])]) -> PathwayFault {
        let (_folder, card) = card();
        let path = card.join("Week.zip");
        fs::write(&path, zip(files)).unwrap();
        read_pathway_at(&path, "Week").unwrap_err()
    }

    #[test]
    fn a_name_that_leads_out_of_the_vault_refuses_the_pathway() {
        for name in [
            "../settings.toml",
            "Day/../../x.md",
            "/etc/passwd",
            "\\x.md",
            "C:/x.md",
            "a\\..\\..\\x.md",
        ] {
            assert_eq!(
                zip_fault(&[("Pathway.md", ABOUT), (name, b"x")]),
                PathwayFault::ClimbsOut { name: name.into() },
                "{name}"
            );
        }
        assert_eq!(parts_of("./Day//x.md"), Ok(vec!["Day", "x.md"]));
    }

    #[test]
    fn a_zip_that_holds_too_much_is_refused() {
        let many: Vec<(String, &[u8])> = (0..=FILES_MOST)
            .map(|n| (format!("{n}.png"), &b""[..]))
            .collect();
        let many: Vec<(&str, &[u8])> = many
            .iter()
            .map(|(name, bytes)| (name.as_str(), *bytes))
            .collect();
        assert_eq!(
            zip_fault(&many),
            PathwayFault::TooManyFiles { most: FILES_MOST }
        );
        // Zeros pack small, so a zip far under its own limit can hold more than the limit.
        let zeros = vec![0_u8; usize::try_from(HELD_MOST * MEGABYTE / 2 + 1).unwrap()];
        assert_eq!(
            zip_fault(&[("a.png", &zeros), ("b.png", &zeros)]),
            PathwayFault::TooMuch {
                megabytes: HELD_MOST
            }
        );
    }

    #[test]
    fn a_zip_that_hides_its_size_still_stops_at_the_limit() {
        let mut held = Held::default();
        assert!(held.add(HELD_MOST * MEGABYTE).is_ok());
        assert_eq!(
            held.add(1),
            Err(PathwayFault::TooMuch {
                megabytes: HELD_MOST
            })
        );
        // A note past the limit, which packs small, with its size in the zip's two records
        // changed to 1 byte: the zip reader refuses it as soon as it grows past that.
        let real = HELD_MOST * MEGABYTE + 1;
        let zeros = vec![0_u8; usize::try_from(real).unwrap()];
        let mut bytes = zip(&[("Pathway.md", &zeros)]);
        let said = u32::try_from(real).unwrap().to_le_bytes();
        let places: Vec<usize> = (0..bytes.len() - 4)
            .filter(|at| bytes.get(*at..at + 4) == Some(&said[..]))
            .collect();
        assert_eq!(places.len(), 2);
        for at in places {
            bytes.splice(at..at + 4, 1_u32.to_le_bytes());
        }
        let (_folder, card) = card();
        let path = card.join("Week.zip");
        fs::write(&path, bytes).unwrap();
        assert_eq!(
            read_pathway_at(&path, "Week"),
            Err(PathwayFault::Unreadable {
                file: "Pathway.md".into(),
                detail: "File is larger than its declared uncompressed size".into(),
            })
        );
    }

    #[test]
    fn a_zip_bigger_than_the_limit_is_not_opened() {
        let (_folder, card) = card();
        let path = card.join("Week.zip");
        let file = fs::File::create(&path).unwrap();
        file.set_len(ZIP_MOST * MEGABYTE + 1).unwrap();
        assert_eq!(
            read_pathway_at(&path, "Week"),
            Err(PathwayFault::ZipTooBig {
                megabytes: ZIP_MOST
            })
        );
        let (_, problems) = read(&card);
        assert_eq!(
            problems,
            ["pathway_unreadable pathway=\"Week\" reason=[the zip is bigger than 20 MB]"]
        );
    }

    #[test]
    fn a_folder_that_holds_too_much_is_refused() {
        let (_folder, card) = card();
        let week = card.join("Week");
        fs::create_dir_all(&week).unwrap();
        for n in 0..=FILES_MOST {
            fs::write(week.join(format!("{n}.png")), "").unwrap();
        }
        assert_eq!(
            read_pathway_at(&week, "Week"),
            Err(PathwayFault::TooManyFiles { most: FILES_MOST })
        );
        let big = card.join("Big");
        fs::create_dir_all(&big).unwrap();
        fs::File::create(big.join("film.png"))
            .unwrap()
            .set_len(HELD_MOST * MEGABYTE + 1)
            .unwrap();
        assert_eq!(
            read_pathway_at(&big, "Big"),
            Err(PathwayFault::TooMuch {
                megabytes: HELD_MOST
            })
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_refuses_its_pathway_and_says_which() {
        let (_folder, card) = card();
        let week = card.join("Week");
        fs::create_dir_all(week.join("Day")).unwrap();
        fs::write(week.join("Pathway.md"), ABOUT).unwrap();
        fs::write(week.join("Day/Lesson.md"), [0xff, 0xfe]).unwrap();
        let fault = read_pathway_at(&week, "Week").unwrap_err();
        assert!(
            matches!(fault, PathwayFault::Unreadable { ref file, .. } if file == "Day/Lesson.md"),
            "{fault:?}"
        );
        assert_eq!(
            zip_fault(&[("Pathway.md", ABOUT), ("Day/Lesson.md", &[0xff, 0xfe])]),
            PathwayFault::Unreadable {
                file: "Day/Lesson.md".into(),
                detail: "it isn't plain text".into(),
            }
        );
        let (_other, card) = self::card();
        fs::write(card.join("Week.zip"), "not a zip").unwrap();
        let (files, problems) = read(&card);
        assert!(files.is_empty());
        assert!(
            problems[0].starts_with(
                "pathway_unreadable pathway=\"Week\" reason=[it isn't a zip that Zonk can open ("
            ),
            "{problems:?}"
        );
        assert_eq!(
            read_pathway_at(&card.join("gone"), "gone")
                .unwrap_err()
                .to_string()
                .split(" (")
                .next(),
            Some("gone can't be read")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_pathway_with_a_link_in_it_is_refused() {
        use std::os::unix::fs::symlink;

        let (_folder, card) = card();
        let folder = card.clone();
        fs::create_dir_all(folder.join("Week/Day")).unwrap();
        fs::write(folder.join("Week/Pathway.md"), ABOUT).unwrap();
        symlink("/etc/hostname", folder.join("Week/Day/Lesson.md")).unwrap();
        assert_eq!(
            read_pathway_at(&folder.join("Week"), "Week"),
            Err(PathwayFault::Link {
                name: "Day/Lesson.md".into()
            })
        );
        symlink(folder.join("Week"), folder.join("Again")).unwrap();
        assert_eq!(
            read_pathway_at(&folder.join("Again"), "Again"),
            Err(PathwayFault::Link {
                name: "Again".into()
            })
        );
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        out.add_symlink(
            "Day/Lesson.md",
            "/etc/hostname",
            SimpleFileOptions::default(),
        )
        .unwrap();
        let path = folder.join("Linked.zip");
        fs::write(&path, out.finish().unwrap().into_inner()).unwrap();
        assert_eq!(
            read_pathway_at(&path, "Linked"),
            Err(PathwayFault::Link {
                name: "Day/Lesson.md".into()
            })
        );
    }

    #[test]
    fn a_pathways_folder_that_cannot_be_looked_in_is_a_problem() {
        let (_folder, card) = card();
        fs::remove_dir(&card).unwrap();
        fs::write(&card, "not a folder").unwrap();
        let (files, problems) = read(&card);
        assert!(files.is_empty());
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].starts_with("pathways_unreadable folder="),
            "{problems:?}"
        );
    }

    #[test]
    fn only_folders_and_zips_have_an_id() {
        assert_eq!(pathway_id("Week", true), Some("Week".into()));
        assert_eq!(pathway_id("Week.zip", false), Some("Week".into()));
        assert_eq!(pathway_id("Week.Zip", false), Some("Week".into()));
        assert_eq!(pathway_id(".zip", false), None);
        assert_eq!(pathway_id("zip", false), None);
        assert_eq!(pathway_id("Week.txt", false), None);
        let (_folder, card) = card();
        let readme = card.join("readme.txt");
        fs::write(&readme, "Not a pathway.").unwrap();
        assert_eq!(read_pathway_at(&readme, "readme"), Ok(None));
    }

    /// Checks the folder `Week` in `card`, with the base HAT's sockets.
    fn check(
        card: &Path,
        files: &[(String, String)],
        unreadable: &[ModuleError],
    ) -> Option<(Vec<String>, usize)> {
        check_pathway(&card.join("Week"), files, unreadable, &Sockets::base_hat())
    }

    #[test]
    fn a_checked_pathway_says_how_much_it_has_or_each_problem() {
        let (_folder, card) = card();
        let week = card.join("Week");
        fs::create_dir_all(week.join("1 Day")).unwrap();
        fs::write(week.join("Pathway.md"), ABOUT).unwrap();
        fs::write(
            week.join("1 Day/One.md"),
            "```zonk\nwhen started\n  wait [1] seconds\n```\n",
        )
        .unwrap();
        fs::write(week.join("1 Day/Two.md"), "Words.").unwrap();
        let fine = vec!["No problems found in 1 tab and 2 lessons.".to_owned()];
        assert_eq!(check(&card, &[], &[]), Some((fine, 0)));
        fs::write(week.join("1 Day/Two.md"), "See [[Nowhere]].").unwrap();
        let unreadable = ModuleError {
            file: "fan.toml".into(),
            fault: zonk_modules::Fault::Unreadable("denied".into()),
        };
        let newer = ("bell.toml".to_owned(), "schema = 9".to_owned());
        let (lines, problems) = check(&card, &[newer], &[unreadable]).unwrap();
        assert_eq!(problems, 3);
        assert_eq!(lines[0], "fan.toml: denied");
        assert!(lines[1].starts_with("bell.toml: "), "{lines:?}");
        assert_eq!(
            lines[2],
            "1 Day/Two.md, line 1: the link [[Nowhere]] goes to no lesson"
        );
    }

    #[test]
    fn checking_what_isnt_a_pathway_gives_nothing_and_a_bad_zip_is_one_problem() {
        let (_folder, card) = card();
        fs::write(card.join("Week"), "a file").unwrap();
        assert_eq!(check(&card, &[], &[]), None);
        assert_eq!(
            check_pathway(Path::new("/"), &[], &[], &Sockets::base_hat()),
            None
        );
        fs::write(card.join("Week.zip"), "not a zip").unwrap();
        let (lines, problems) =
            check_pathway(&card.join("Week.zip"), &[], &[], &Sockets::base_hat()).unwrap();
        assert_eq!(problems, 1);
        assert!(
            lines[0].starts_with("I can't read this pathway: it isn't a zip"),
            "{lines:?}"
        );
        fs::remove_file(card.join("Week")).unwrap();
        fs::create_dir(card.join("Week")).unwrap();
        assert_eq!(
            check(&card, &[], &[]),
            Some((
                vec![
                    "I can't read this pathway: there is no Pathway.md at the top of the pathway."
                        .to_owned()
                ],
                1
            ))
        );
    }
}
