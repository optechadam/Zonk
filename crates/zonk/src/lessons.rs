//! `zonk lessons check`: reads a teacher's pathway as the Pi would, with the same limits, and
//! says what is wrong with it, so it can be fixed before it goes on the SD card. It needs no Pi.

use std::path::Path;

use zonk_errors::{ZonkError, words};
use zonk_hat::Hat;
use zonk_modules::Modules;
use zonk_web::read_pathway;

use crate::{
    error::ProgramError,
    options::Flag,
    pathways::{pathway_id, read_pathway_at},
    say,
    settings::module_files_in,
};

/// The options of `zonk lessons check`.
pub const FLAGS: [Flag; 1] = [Flag {
    short: "-m",
    long: "--modules",
    value: "<folder>",
    about: words::HELP_MODULES,
}];

/// Checks the pathway named after `check`, and prints what is wrong with it.
pub fn run(typed: &[&str]) -> Result<(), ZonkError> {
    let (pathway, modules) = read_typed(typed)?;
    let (lines, problems) = check(Path::new(pathway), modules.map(Path::new))?;
    for line in lines {
        say(&line)?;
    }
    if problems == 0 {
        Ok(())
    } else {
        Err(ProgramError::PathwayProblems { count: problems }.into())
    }
}

/// The pathway and the modules folder typed after `zonk lessons`.
fn read_typed<'a>(typed: &[&'a str]) -> Result<(&'a str, Option<&'a str>), ZonkError> {
    let wrong = |hint: String| ZonkError::from(ProgramError::BadCommand { hint });
    let Some((&"check", rest)) = typed.split_first() else {
        return Err(wrong(words::TRY_HELP.into()));
    };
    let (mut pathway, mut modules) = (None, None);
    let mut rest = rest.iter().copied();
    while let Some(word) = rest.next() {
        if let Some(folder) = word.strip_prefix("--modules=") {
            modules = Some(folder);
        } else if word == "-m" || word == "--modules" {
            modules = Some(rest.next().ok_or_else(|| wrong(words::type_after(word)))?);
        } else if word.starts_with('-') {
            return Err(wrong(words::unknown_option(word)));
        } else if pathway.replace(word).is_some() {
            return Err(wrong(words::NOT_A_PATHWAY.into()));
        }
    }
    let pathway = pathway.ok_or_else(|| wrong(words::NOT_A_PATHWAY.into()))?;
    Ok((pathway, modules))
}

/// What is wrong with the pathway at `path`, a line for each problem, and how many there are.
/// Its samples are read with the built-in modules and the module files in `modules`. A pathway
/// with nothing wrong gets one line that says how much it has.
fn check(path: &Path, modules: Option<&Path>) -> Result<(Vec<String>, usize), ZonkError> {
    let not_a_pathway = || {
        ZonkError::from(ProgramError::BadCommand {
            hint: words::NOT_A_PATHWAY.into(),
        })
    };
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let id = name
        .and_then(|name| pathway_id(&name, path.is_dir()))
        .ok_or_else(not_a_pathway)?;
    let mut lines = Vec::new();
    let (files, unreadable) = modules.map(module_files_in).unwrap_or_default();
    let sockets = Hat::all_sockets();
    let modules = Modules::read(&files, &sockets);
    let module_problems = unreadable
        .into_iter()
        .chain(modules.problems().iter().cloned());
    lines.extend(module_problems.map(|problem| format!("{}: {}", problem.file, problem.fault)));
    let read = read_pathway_at(path, &id).map(|files| files.ok_or(()));
    match read {
        Ok(Err(())) => return Err(not_a_pathway()),
        Ok(Ok(files)) => match read_pathway(&files, &modules, &sockets) {
            Ok((pathway, notes)) => {
                lines.extend(notes.iter().map(ToString::to_string));
                if lines.is_empty() {
                    let lessons = pathway.tabs.iter().map(|tab| tab.lessons.len()).sum();
                    return Ok((vec![words::pathway_fine(pathway.tabs.len(), lessons)], 0));
                }
            }
            Err(fault) => lines.push(words::pathway_unreadable(&fault.to_string())),
        },
        Err(fault) => lines.push(words::pathway_unreadable(&fault.to_string())),
    }
    let problems = lines.len();
    Ok((lines, problems))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A folder with a pathway in it, with these notes, and a modules folder beside it.
    fn vault(notes: &[(&str, &str)]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (path, text) in notes {
            let path = folder.path().join("Week").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fs::create_dir_all(folder.path().join("modules")).unwrap();
        folder
    }

    const ABOUT: (&str, &str) = ("Pathway.md", "---\ntitle: Week\n---\n");

    fn checked(folder: &tempfile::TempDir, modules: bool) -> (Vec<String>, usize) {
        let modules = modules.then(|| folder.path().join("modules"));
        check(&folder.path().join("Week"), modules.as_deref()).unwrap()
    }

    #[test]
    fn a_good_pathway_says_how_much_it_has() {
        let folder = vault(&[
            ABOUT,
            (
                "1 Day/1 One.md",
                "```zonk\nwhen started\n  wait [1] seconds\n```\n",
            ),
            ("1 Day/2 Two.md", "Words.\n"),
            ("2 Day/Three.md", "Words.\n"),
        ]);
        assert_eq!(
            checked(&folder, false),
            (
                vec!["No problems found in 2 tabs and 3 lessons.".to_owned()],
                0
            )
        );
        assert_eq!(
            run(&["check", folder.path().join("Week").to_str().unwrap()]),
            Ok(())
        );
    }

    #[test]
    fn each_problem_has_its_file_and_line_and_the_check_fails() {
        let folder = vault(&[
            ABOUT,
            (
                "Day/One.md",
                "Go to [[Nowhere]].\n\n```zonk\nfly away\n```\n",
            ),
        ]);
        assert_eq!(
            checked(&folder, false),
            (
                vec![
                    "Day/One.md, line 1: the link [[Nowhere]] goes to no lesson".to_owned(),
                    "Day/One.md, line 4: the block sample stays text, because no block has these words".to_owned(),
                ],
                2
            )
        );
        let path = folder.path().join("Week");
        let error = run(&["check", path.to_str().unwrap()]).unwrap_err();
        assert_eq!(
            error,
            ZonkError::from(ProgramError::PathwayProblems { count: 2 })
        );
        assert_eq!(
            error.message(),
            "I found 2 problems in the pathway. Fix them, then check it again."
        );
        let broken = vault(&[("Day/One.md", "Words.\n")]);
        assert_eq!(
            checked(&broken, false),
            (
                vec![
                    "I can't read this pathway: there is no Pathway.md at the top of the pathway."
                        .to_owned()
                ],
                1
            )
        );
    }

    /// A module file for a part with one block of its own.
    const DOORBELL: &str = r#"schema = 1
id = "doorbell"
name = "doorbell"
sockets = "digital"
icon = "button"
tested = false

[signals]
ring = { type = "digital_in", pin = 1, pull = "down" }

[[blocks]]
id = "when_rings"
category = "events"
text = "when doorbell {socket} rings"
use = "ring.turned_on"
"#;

    #[test]
    fn a_sample_can_use_a_module_from_the_modules_folder() {
        let folder = vault(&[
            ABOUT,
            (
                "Day/One.md",
                "```zonk\nwhen doorbell [D16] rings\n  wait [1] seconds\n```\n",
            ),
        ]);
        let (lines, problems) = checked(&folder, true);
        assert_eq!(problems, 1, "{lines:?}");
        fs::write(folder.path().join("modules/doorbell.toml"), DOORBELL).unwrap();
        assert_eq!(
            checked(&folder, true).1,
            0,
            "{:?}",
            checked(&folder, true).0
        );
        assert_eq!(checked(&folder, false).1, 1);
        // A module file with a mistake is a problem too.
        let newer = DOORBELL
            .replace("schema = 1", "schema = 9")
            .replace("doorbell", "bell");
        fs::write(folder.path().join("modules/broken.toml"), newer).unwrap();
        let (lines, problems) = checked(&folder, true);
        assert_eq!(problems, 1, "{lines:?}");
        assert_eq!(lines, ["broken.toml: schema must be 1, not 9"]);
    }

    #[test]
    fn a_zip_is_checked_the_same_way_and_other_files_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let readme = folder.path().join("readme.txt");
        fs::write(&readme, "Not a pathway.").unwrap();
        let not_a_pathway = Err(ZonkError::from(ProgramError::BadCommand {
            hint: words::NOT_A_PATHWAY.into(),
        }));
        assert_eq!(check(&readme, None), not_a_pathway);
        assert_eq!(check(Path::new("/"), None), not_a_pathway);
        let zip = folder.path().join("Week.zip");
        fs::write(&zip, "not a zip").unwrap();
        let (lines, problems) = check(&zip, None).unwrap();
        assert_eq!(problems, 1);
        assert!(
            lines[0].starts_with("I can't read this pathway: it isn't a zip that Zonk can open"),
            "{lines:?}"
        );
    }

    #[test]
    fn what_is_typed_names_the_pathway_and_the_modules() {
        assert_eq!(read_typed(&["check", "week.zip"]), Ok(("week.zip", None)));
        for typed in [
            &["check", "week.zip", "-m", "mods"][..],
            &["check", "--modules", "mods", "week.zip"],
            &["check", "--modules=mods", "week.zip"],
        ] {
            assert_eq!(
                read_typed(typed),
                Ok(("week.zip", Some("mods"))),
                "{typed:?}"
            );
        }
        let hint = |hint: &str| {
            Err(ZonkError::from(ProgramError::BadCommand {
                hint: hint.into(),
            }))
        };
        assert_eq!(read_typed(&["check"]), hint(words::NOT_A_PATHWAY));
        assert_eq!(
            read_typed(&["check", "a.zip", "b.zip"]),
            hint(words::NOT_A_PATHWAY)
        );
        assert_eq!(
            read_typed(&["check", "a.zip", "-m"]),
            hint(&words::type_after("-m"))
        );
        assert_eq!(
            read_typed(&["check", "-x"]),
            hint(&words::unknown_option("-x"))
        );
        assert_eq!(read_typed(&["look"]), hint(words::TRY_HELP));
        assert_eq!(read_typed(&[]), hint(words::TRY_HELP));
    }
}
