//! `check`, typed after `zonk lessons` on a Pi or after `zonk-lessons` on a teacher's computer.
//! Both programs call [`check_typed`], so they take the same options and say the same lines for
//! the same pathway. Each gives its own sockets and its own sentences, which name the program.

use std::{io::Write, path::Path};

use zonk_board::Sockets;
use zonk_errors::{
    CommandError, ZonkError,
    command::{say, wrong},
    words,
};
use zonk_modules::module_files_in;

use crate::vault::check_pathway;

/// The sentences a program's `check` says when what is typed after it is wrong. Each names the
/// program, so it says what to type in that program.
#[derive(Debug, Clone, Copy)]
pub struct CheckWords {
    /// No pathway was given, or two, or what was given isn't a zip or folder.
    pub not_a_pathway: &'static str,
    /// A word that looks like an option the check doesn't know.
    pub unknown_option: fn(&str) -> String,
}

/// Checks the pathway named in `typed`, the words after `check`, and writes what is wrong with
/// it to `out`, a line for each problem. A pathway with nothing wrong gets one line that says
/// how much it has. Its samples are read with the built-in modules, `sockets` and the module
/// files in the folder after `-m` or `--modules`, if one is given.
///
/// # Errors
///
/// [`CommandError::BadCommand`] with a sentence from `sentences` if the words aren't one
/// pathway and its options, or the pathway isn't a zip or folder;
/// [`CommandError::PathwayProblems`] after the lines if there is anything wrong with it; and
/// [`CommandError::PrintFailed`] if `out` can't be written to.
pub fn check_typed(
    typed: &[&str],
    sockets: &Sockets,
    sentences: &CheckWords,
    out: &mut impl Write,
) -> Result<(), ZonkError> {
    let (pathway, modules) = read_typed(typed, sentences)?;
    let (files, unreadable) = modules
        .map(|folder| module_files_in(Path::new(folder)))
        .unwrap_or_default();
    let (lines, problems) = check_pathway(Path::new(pathway), &files, &unreadable, sockets)
        .ok_or_else(|| wrong(sentences.not_a_pathway))?;
    for line in lines {
        say(out, &line)?;
    }
    if problems == 0 {
        Ok(())
    } else {
        Err(CommandError::PathwayProblems { count: problems }.into())
    }
}

/// The pathway and the modules folder typed after `check`.
fn read_typed<'a>(
    typed: &[&'a str],
    sentences: &CheckWords,
) -> Result<(&'a str, Option<&'a str>), ZonkError> {
    let (mut pathway, mut modules) = (None, None);
    let mut rest = typed.iter().copied();
    while let Some(word) = rest.next() {
        if let Some(folder) = word.strip_prefix("--modules=") {
            modules = Some(folder);
        } else if word == "-m" || word == "--modules" {
            modules = Some(rest.next().ok_or_else(|| wrong(words::type_after(word)))?);
        } else if word.starts_with('-') {
            return Err(wrong((sentences.unknown_option)(word)));
        } else if pathway.replace(word).is_some() {
            return Err(wrong(sentences.not_a_pathway));
        }
    }
    let pathway = pathway.ok_or_else(|| wrong(sentences.not_a_pathway))?;
    Ok((pathway, modules))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// What `zonk lessons check` says.
    const ZONK: CheckWords = CheckWords {
        not_a_pathway: words::NOT_A_PATHWAY,
        unknown_option: words::unknown_option,
    };

    /// What `zonk-lessons check` says.
    const ZONK_LESSONS: CheckWords = CheckWords {
        not_a_pathway: words::LESSONS_NOT_A_PATHWAY,
        unknown_option: words::lessons_unknown_option,
    };

    /// What checking with these words writes, and how it ends.
    fn ran(typed: &[&str], sentences: &CheckWords) -> (String, Result<(), ZonkError>) {
        let mut out = Vec::new();
        let done = check_typed(typed, &Sockets::base_hat(), sentences, &mut out);
        (String::from_utf8(out).unwrap(), done)
    }

    /// A folder with the pathway `Week` in it, with these notes, and a modules folder beside it.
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

    fn week(folder: &tempfile::TempDir) -> String {
        folder.path().join("Week").to_str().unwrap().to_owned()
    }

    fn modules(folder: &tempfile::TempDir) -> String {
        folder.path().join("modules").to_str().unwrap().to_owned()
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
            ran(&[&week(&folder)], &ZONK),
            (
                "No problems found in 2 tabs and 3 lessons.\n".to_owned(),
                Ok(())
            )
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
        let (said, done) = ran(&[&week(&folder)], &ZONK);
        assert_eq!(
            said,
            "Day/One.md, line 1: the link [[Nowhere]] goes to no lesson\n\
             Day/One.md, line 4: the block sample stays text, because no block has these words\n"
        );
        let error = done.unwrap_err();
        assert_eq!(
            error,
            ZonkError::from(CommandError::PathwayProblems { count: 2 })
        );
        assert_eq!(
            error.message(),
            "I found 2 problems in the pathway. Fix them, then check it again."
        );
        // Both programs say the same lines, and end the same way.
        assert_eq!(ran(&[&week(&folder)], &ZONK_LESSONS), (said, Err(error)));
        let broken = vault(&[("Day/One.md", "Words.\n")]);
        assert_eq!(
            ran(&[&week(&broken)], &ZONK),
            (
                "I can't read this pathway: there is no Pathway.md at the top of the pathway.\n"
                    .to_owned(),
                Err(CommandError::PathwayProblems { count: 1 }.into())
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
    fn a_sample_can_use_a_module_from_the_modules_folder_however_it_is_typed() {
        let folder = vault(&[
            ABOUT,
            (
                "Day/One.md",
                "```zonk\nwhen doorbell [D16] rings\n  wait [1] seconds\n```\n",
            ),
        ]);
        let (week, modules) = (week(&folder), modules(&folder));
        let given = format!("--modules={modules}");
        let ways = [
            vec![week.as_str(), "-m", &modules],
            vec!["--modules", &modules, &week],
            vec![&given, &week],
        ];
        for typed in &ways {
            let (said, done) = ran(typed, &ZONK);
            assert_eq!(done, Err(CommandError::PathwayProblems { count: 1 }.into()));
            assert_eq!(
                said,
                "Day/One.md, line 2: the block sample stays text, because no block has these words\n"
            );
        }
        fs::write(folder.path().join("modules/doorbell.toml"), DOORBELL).unwrap();
        for typed in &ways {
            for sentences in [&ZONK, &ZONK_LESSONS] {
                let (said, done) = ran(typed, sentences);
                assert_eq!(done, Ok(()), "{typed:?}: {said}");
            }
        }
        // Without the folder, the module isn't there.
        assert!(ran(&[&week], &ZONK).1.is_err());
        // A module file with a mistake is a problem too.
        let newer = DOORBELL
            .replace("schema = 1", "schema = 9")
            .replace("doorbell", "bell");
        fs::write(folder.path().join("modules/broken.toml"), newer).unwrap();
        assert_eq!(
            ran(&[&week, "-m", &modules], &ZONK),
            (
                "broken.toml: schema must be 1, not 9\n".to_owned(),
                Err(CommandError::PathwayProblems { count: 1 }.into())
            )
        );
    }

    #[test]
    fn a_zip_is_checked_the_same_way_and_other_files_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let readme = folder.path().join("readme.txt");
        fs::write(&readme, "Not a pathway.").unwrap();
        for (sentences, not_a_pathway) in [
            (&ZONK, words::NOT_A_PATHWAY),
            (&ZONK_LESSONS, words::LESSONS_NOT_A_PATHWAY),
        ] {
            for path in [readme.to_str().unwrap(), "/"] {
                assert_eq!(
                    ran(&[path], sentences),
                    (String::new(), Err(wrong(not_a_pathway)))
                );
            }
        }
        let zip = folder.path().join("Week.zip");
        fs::write(&zip, "not a zip").unwrap();
        let (said, done) = ran(&[zip.to_str().unwrap()], &ZONK);
        assert_eq!(done, Err(CommandError::PathwayProblems { count: 1 }.into()));
        assert!(
            said.starts_with("I can't read this pathway: it isn't a zip that Zonk can open"),
            "{said}"
        );
    }

    #[test]
    fn what_is_typed_names_the_pathway_and_the_modules() {
        assert_eq!(read_typed(&["week.zip"], &ZONK), Ok(("week.zip", None)));
        for typed in [
            &["week.zip", "-m", "mods"][..],
            &["--modules", "mods", "week.zip"],
            &["--modules=mods", "week.zip"],
        ] {
            assert_eq!(
                read_typed(typed, &ZONK),
                Ok(("week.zip", Some("mods"))),
                "{typed:?}"
            );
        }
        // The last folder given is the one used.
        assert_eq!(
            read_typed(&["-m", "a", "week.zip", "--modules=b"], &ZONK),
            Ok(("week.zip", Some("b")))
        );
    }

    #[test]
    fn words_typed_wrong_are_turned_down_with_the_callers_own_sentence() {
        for (sentences, not_a_pathway, unknown) in [
            (&ZONK, words::NOT_A_PATHWAY, words::unknown_option("-x")),
            (
                &ZONK_LESSONS,
                words::LESSONS_NOT_A_PATHWAY,
                words::lessons_unknown_option("-x"),
            ),
        ] {
            let turned_down = |typed: &[&str], hint: &str| {
                assert_eq!(
                    ran(typed, sentences),
                    (String::new(), Err(wrong(hint))),
                    "{typed:?}"
                );
            };
            turned_down(&[], not_a_pathway);
            turned_down(&["-m", "mods"], not_a_pathway);
            turned_down(&["a.zip", "b.zip"], not_a_pathway);
            turned_down(&["-x"], &unknown);
            turned_down(&["a.zip", "-x"], &unknown);
            turned_down(&["a.zip", "-m"], &words::type_after("-m"));
            turned_down(&["a.zip", "--modules"], &words::type_after("--modules"));
        }
    }
}
