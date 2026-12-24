//! `zonk-lessons check`: checks a teacher's pathway on their own computer, with the same rules
//! and limits as a Pi, so it can be fixed before it goes on the SD card. It has no hardware
//! code, so it runs on Windows, macOS and Linux.

use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use zonk_board::Sockets;
use zonk_errors::{CommandError, ZonkError, words};
use zonk_modules::module_files_in;
use zonk_web::check_pathway;

/// Where the help's explanations start.
const ABOUT_AT: usize = 30;

fn main() -> ExitCode {
    let done = read_words(env::args_os().skip(1)).and_then(|typed| {
        let typed: Vec<&str> = typed.iter().map(String::as_str).collect();
        run(&typed, &mut io::stdout())
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}\n  {error}", error.message());
            ExitCode::FAILURE
        }
    }
}

/// Does what the words typed after `zonk-lessons` ask, and writes what it finds to `out`.
fn run(typed: &[&str], out: &mut impl Write) -> Result<(), ZonkError> {
    match typed {
        [] => say(out, &format!("{}\n\n{}", about(), help())),
        [.., "-h" | "--help"] | ["help"] => say(out, &help()),
        ["check", rest @ ..] => {
            let (pathway, modules) = read_check(rest)?;
            let (lines, problems) = check(Path::new(pathway), modules.map(Path::new))?;
            for line in lines {
                say(out, &line)?;
            }
            if problems == 0 {
                Ok(())
            } else {
                Err(CommandError::PathwayProblems { count: problems }.into())
            }
        }
        _ => Err(wrong(words::LESSONS_TRY_HELP.into())),
    }
}

/// A command typed wrong, with what to type instead.
fn wrong(hint: String) -> ZonkError {
    CommandError::BadCommand { hint }.into()
}

/// The pathway and the modules folder typed after `zonk-lessons check`.
fn read_check<'a>(typed: &[&'a str]) -> Result<(&'a str, Option<&'a str>), ZonkError> {
    let (mut pathway, mut modules) = (None, None);
    let mut rest = typed.iter().copied();
    while let Some(word) = rest.next() {
        if let Some(folder) = word.strip_prefix("--modules=") {
            modules = Some(folder);
        } else if word == "-m" || word == "--modules" {
            modules = Some(rest.next().ok_or_else(|| wrong(words::type_after(word)))?);
        } else if word.starts_with('-') {
            return Err(wrong(words::lessons_unknown_option(word)));
        } else if pathway.replace(word).is_some() {
            return Err(wrong(words::LESSONS_NOT_A_PATHWAY.into()));
        }
    }
    let pathway = pathway.ok_or_else(|| wrong(words::LESSONS_NOT_A_PATHWAY.into()))?;
    Ok((pathway, modules))
}

/// What is wrong with the pathway at `path`, a line for each problem, and how many there are,
/// with the module files in `modules` as well as the built-in ones.
fn check(path: &Path, modules: Option<&Path>) -> Result<(Vec<String>, usize), ZonkError> {
    let (files, unreadable) = modules.map(module_files_in).unwrap_or_default();
    check_pathway(path, &files, &unreadable, &Sockets::base_hat())
        .ok_or_else(|| wrong(words::LESSONS_NOT_A_PATHWAY.into()))
}

/// The words typed after `zonk-lessons`. A word that isn't text, which a file name can be, is
/// a mistake like any other.
fn read_words(typed: impl Iterator<Item = OsString>) -> Result<Vec<String>, ZonkError> {
    typed
        .map(|word| {
            word.into_string()
                .map_err(|_not_text| wrong(words::LESSONS_WORD_NOT_TEXT.into()))
        })
        .collect()
}

/// Version, license and source address.
fn about() -> String {
    format!(
        "zonk-lessons {}\nLicense: {}\nSource: {}",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_LICENSE"),
        env!("CARGO_PKG_REPOSITORY"),
    )
}

/// What each command and option does, one to a line, laid out as `zonk help` is.
fn help() -> String {
    [
        ("zonk-lessons check <pathway>", words::LESSONS_HELP_CHECK),
        ("  -m, --modules <folder>", words::HELP_MODULES),
        ("zonk-lessons help", words::HELP_HELP),
    ]
    .map(|(typed, about)| format!("{typed:ABOUT_AT$}{about}"))
    .join("\n")
}

/// Writes a line.
fn say(out: &mut impl Write, text: &str) -> Result<(), ZonkError> {
    writeln!(out, "{text}").map_err(|error| {
        CommandError::PrintFailed {
            detail: error.to_string(),
        }
        .into()
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// What `zonk-lessons` writes for these words, and how it ends.
    fn ran(typed: &[&str]) -> (String, Result<(), ZonkError>) {
        let mut out = Vec::new();
        let result = run(typed, &mut out);
        (String::from_utf8(out).unwrap(), result)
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

    #[test]
    fn a_good_pathway_says_how_much_it_has() {
        let folder = vault(&[
            ABOUT,
            (
                "1 Day/1 One.md",
                "```zonk\nwhen started\n  wait [1] seconds\n```\n",
            ),
            ("2 Day/Two.md", "Words.\n"),
        ]);
        let (said, result) = ran(&["check", &week(&folder)]);
        assert_eq!(said, "No problems found in 2 tabs and 2 lessons.\n");
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn a_broken_pathway_says_each_problem_and_fails_with_how_many() {
        let folder = vault(&[
            ABOUT,
            (
                "Day/One.md",
                "Go to [[Nowhere]].\n\n```zonk\nfly away\n```\n",
            ),
        ]);
        let (said, result) = ran(&["check", &week(&folder)]);
        assert_eq!(
            said,
            "Day/One.md, line 1: the link [[Nowhere]] goes to no lesson\n\
             Day/One.md, line 4: the block sample stays text, because no block has these words\n"
        );
        let error = result.unwrap_err();
        assert_eq!(error, CommandError::PathwayProblems { count: 2 }.into());
        assert_eq!(
            error.message(),
            "I found 2 problems in the pathway. Fix them, then check it again."
        );
    }

    /// A module file for a doorbell, with a block of its own.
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
        let modules = folder.path().join("modules");
        fs::write(modules.join("doorbell.toml"), DOORBELL).unwrap();
        let modules = modules.to_str().unwrap();
        assert_eq!(ran(&["check", &week(&folder), "-m", modules]).1, Ok(()));
        let typed = format!("--modules={modules}");
        assert_eq!(ran(&["check", &typed, &week(&folder)]).1, Ok(()));
        let (said, result) = ran(&["check", &week(&folder)]);
        assert!(result.is_err(), "{said}");
    }

    #[test]
    fn alone_it_says_what_it_is_and_what_it_does() {
        let (said, result) = ran(&[]);
        assert_eq!(result, Ok(()));
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(
            lines[0],
            format!("zonk-lessons {}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(lines[1], "License: AGPL-3.0-or-later");
        assert_eq!(lines[2], "Source: https://github.com/optechadam/Zonk");
        assert_eq!(
            lines[4..],
            [
                "zonk-lessons check <pathway>  Check a pathway's zip or folder",
                "  -m, --modules <folder>      Also use the module files in this folder",
                "zonk-lessons help             Show this",
            ]
        );
        for typed in [
            &["help"][..],
            &["-h"],
            &["--help"],
            &["check", "week.zip", "-h"],
        ] {
            let (said, result) = ran(typed);
            assert_eq!(
                (said.as_str(), result),
                (format!("{}\n", help()).as_str(), Ok(())),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn words_typed_wrong_say_what_to_type_instead() {
        let hint = |hint: &str| Err(wrong(hint.into()));
        assert_eq!(ran(&["look"]).1, hint(words::LESSONS_TRY_HELP));
        assert_eq!(ran(&["check"]).1, hint(words::LESSONS_NOT_A_PATHWAY));
        assert_eq!(
            ran(&["check", "a.zip", "b.zip"]).1,
            hint(words::LESSONS_NOT_A_PATHWAY)
        );
        assert_eq!(
            ran(&["check", "a.zip", "-m"]).1,
            hint(&words::type_after("-m"))
        );
        assert_eq!(
            ran(&["check", "-x"]).1,
            hint(&words::lessons_unknown_option("-x"))
        );
        let folder = tempfile::tempdir().unwrap();
        let readme = folder.path().join("readme.txt");
        fs::write(&readme, "Not a pathway.").unwrap();
        assert_eq!(
            ran(&["check", readme.to_str().unwrap()]).1,
            hint(words::LESSONS_NOT_A_PATHWAY)
        );
    }

    #[test]
    fn words_are_read_unless_one_isnt_text() {
        let typed = ["check", "week.zip"].map(OsString::from);
        assert_eq!(
            read_words(typed.into_iter()),
            Ok(vec!["check".to_owned(), "week.zip".to_owned()])
        );
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;

            let broken = [OsString::from("check"), OsString::from_vec(vec![0xff])];
            assert_eq!(
                read_words(broken.into_iter()),
                Err(wrong(words::LESSONS_WORD_NOT_TEXT.into()))
            );
        }
    }

    /// Output that can't be written to.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("closed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn output_that_cant_be_written_is_a_problem() {
        let error = run(&["help"], &mut Closed).unwrap_err();
        assert_eq!(
            error,
            CommandError::PrintFailed {
                detail: "closed".into()
            }
            .into()
        );
    }
}
