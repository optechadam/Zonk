//! What is typed after `zonk-pi-test`, and the whole program from those words to its report.
//! `main` only adds the real terminal, Ctrl+C and the class code.

use std::{io::Write, path::Path, sync::atomic::AtomicBool};

use zonk_errors::{CommandError, ZonkError};

use crate::{
    PiTestError,
    check::read_checks,
    person::{Terminal, say},
    report::Verdict,
    run::run_checks,
    words,
};

/// The environment variable the class code is read from.
pub const CLASS_CODE_VARIABLE: &str = "ZONK_CLASS_CODE";

/// Where the help's explanations start.
const ABOUT_AT: usize = 44;

/// What the words typed ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command<'a> {
    /// The version, license, source address and the help.
    About,
    /// The help.
    Help,
    /// Run the checks.
    Check {
        /// The Pi's address.
        address: &'a str,
        /// The folder of checks.
        folder: &'a str,
        /// Whether a person is there to answer.
        questions: bool,
    },
}

/// A command typed wrong, with what to type instead.
fn wrong(hint: String) -> ZonkError {
    CommandError::BadCommand { hint }.into()
}

/// Reads the words typed after `zonk-pi-test`.
///
/// # Errors
///
/// [`CommandError::BadCommand`] if they aren't a Pi's address and a folder of checks.
pub fn read_command<'a>(typed: &[&'a str]) -> Result<Command<'a>, ZonkError> {
    match typed {
        [] => return Ok(Command::About),
        [.., "-h" | "--help"] | ["help"] => return Ok(Command::Help),
        _ => {}
    }
    let mut questions = true;
    let mut places = Vec::new();
    for word in typed {
        if *word == "--no-questions" {
            questions = false;
        } else if word.starts_with('-') {
            return Err(wrong(words::unknown_option(word)));
        } else {
            places.push(*word);
        }
    }
    match places.as_slice() {
        [address, folder] => Ok(Command::Check {
            address,
            folder,
            questions,
        }),
        _ => Err(wrong(words::NEEDS_PI_AND_CHECKS.into())),
    }
}

/// Version, license and source address.
#[must_use]
pub fn about() -> String {
    format!(
        "zonk-pi-test {}\nLicense: {}\nSource: {}",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_LICENSE"),
        env!("CARGO_PKG_REPOSITORY"),
    )
}

/// What can be typed, one to a line, laid out as `zonk help` is.
#[must_use]
pub fn help() -> String {
    let lines = [
        ("zonk-pi-test <address> <checks folder>", words::HELP_RUN),
        ("  --no-questions", words::HELP_NO_QUESTIONS),
        ("zonk-pi-test help", words::HELP_HELP),
    ]
    .map(|(typed, about)| format!("{typed:ABOUT_AT$}{about}"))
    .join("\n");
    format!("{lines}\n{}", words::HELP_CLASS_CODE)
}

/// The class code: from the environment if it is there, or typed at a prompt that doesn't show
/// it. It is never printed or written down.
///
/// # Errors
///
/// [`PiTestError::NoClassCode`] if there is none in the environment and no terminal to ask in.
pub fn class_code(
    from_environment: Option<String>,
    prompt: impl FnOnce(&str) -> std::io::Result<String>,
) -> Result<String, ZonkError> {
    if let Some(code) = from_environment.filter(|code| !code.trim().is_empty()) {
        return Ok(code);
    }
    prompt(words::CLASS_CODE_PROMPT).map_err(|error| {
        PiTestError::NoClassCode {
            detail: error.to_string(),
        }
        .into()
    })
}

/// Does what the words typed after `zonk-pi-test` ask. What the person reads goes to `out`,
/// and what they type comes from `typed_line`, which gives `None` when they can type no more.
/// `class_code` is asked only if the Pi wants a class code.
///
/// # Errors
///
/// If the words aren't understood, the checks can't be read or the Pi can't be used, and
/// [`PiTestError::ChecksNotPassed`] or [`PiTestError::CutShort`] after the report if not every
/// check ran and passed.
pub fn run(
    typed: &[&str],
    out: &mut impl Write,
    typed_line: impl FnMut() -> Option<String>,
    class_code: impl FnOnce() -> Result<String, ZonkError>,
    stop: &AtomicBool,
) -> Result<(), ZonkError> {
    let (address, folder, questions) = match read_command(typed)? {
        Command::About => return say(out, &format!("{}\n\n{}", about(), help())),
        Command::Help => return say(out, &help()),
        Command::Check {
            address,
            folder,
            questions,
        } => (address, folder, questions),
    };
    let checks = read_checks(Path::new(folder))?;
    let mut person = Terminal::new(typed_line, &mut *out);
    let report = run_checks(address, &checks, questions, class_code, &mut person, stop)?;
    say(out, "")?;
    for line in report.lines() {
        say(out, &line)?;
    }
    match report.count(Verdict::DidNotPass) {
        0 if report.cut_short => Err(PiTestError::CutShort.into()),
        0 => Ok(()),
        count => Err(PiTestError::ChecksNotPassed { count }.into()),
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[test]
    fn the_words_typed_say_which_pi_and_which_checks() {
        let check = |questions| Command::Check {
            address: "zonk.local",
            folder: "checks",
            questions,
        };
        assert_eq!(read_command(&["zonk.local", "checks"]), Ok(check(true)));
        for typed in [
            ["zonk.local", "checks", "--no-questions"],
            ["--no-questions", "zonk.local", "checks"],
            ["zonk.local", "--no-questions", "checks"],
        ] {
            assert_eq!(read_command(&typed), Ok(check(false)));
        }
        assert_eq!(read_command(&[]), Ok(Command::About));
        assert_eq!(read_command(&["help"]), Ok(Command::Help));
        assert_eq!(read_command(&["zonk.local", "-h"]), Ok(Command::Help));
        assert_eq!(read_command(&["--help"]), Ok(Command::Help));
    }

    #[test]
    fn words_that_arent_understood_say_what_to_type() {
        for typed in [
            &["zonk.local"][..],
            &["zonk.local", "checks", "more"],
            &["--no-questions"],
        ] {
            assert_eq!(
                read_command(typed).unwrap_err().message(),
                "I don't understand that. Give the Pi's address and the folder of checks. \
                 Try: zonk-pi-test zonk.local checks",
                "{typed:?}"
            );
        }
        assert_eq!(
            read_command(&["zonk.local", "checks", "--fast"])
                .unwrap_err()
                .message(),
            "I don't understand that. I don't know --fast. Try: zonk-pi-test help"
        );
    }

    #[test]
    fn help_and_about_are_written_out() {
        let stop = AtomicBool::new(false);
        let no_code = || panic!("nothing asks for a class code here");
        let mut out = Vec::new();
        run(&["help"], &mut out, || None, no_code, &stop).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "zonk-pi-test <address> <checks folder>      Run each check in the folder on that Pi\n\
             \x20 --no-questions                            Leave out the checks that need a person\n\
             zonk-pi-test help                           Show this\n\
             The class code comes from ZONK_CLASS_CODE, or I ask you for it.\n"
        );
        let mut out = Vec::new();
        run(&[], &mut out, || None, no_code, &stop).unwrap();
        let said = String::from_utf8(out).unwrap();
        assert!(said.starts_with("zonk-pi-test "), "{said}");
        assert!(said.contains("License: AGPL-3.0-or-later\n"), "{said}");
        assert!(said.ends_with(&format!("\n\n{}\n", help())), "{said}");
    }

    #[test]
    fn the_class_code_comes_from_the_environment_before_a_prompt() {
        let never = |_: &str| -> io::Result<String> { panic!("it asked") };
        assert_eq!(class_code(Some("rocket".into()), never).unwrap(), "rocket");
        let typed = |prompt: &str| {
            assert_eq!(prompt, "Class code: ");
            Ok("comet".to_owned())
        };
        assert_eq!(class_code(None, typed).unwrap(), "comet");
        assert_eq!(class_code(Some("  ".into()), typed).unwrap(), "comet");
        let nowhere = |_: &str| Err(io::Error::other("not a terminal"));
        let error = class_code(None, nowhere).unwrap_err();
        assert_eq!(error.code(), "no_class_code");
        assert_eq!(
            error.message(),
            "I can't ask for the class code here. Put it in ZONK_CLASS_CODE, then try again."
        );
    }

    #[test]
    fn a_folder_without_checks_ends_before_any_pi_is_asked() {
        let folder = tempfile::tempdir().unwrap();
        let stop = AtomicBool::new(false);
        let mut out = Vec::new();
        let typed = ["192.0.2.1", folder.path().to_str().unwrap()];
        let no_code = || panic!("nothing asks for a class code here");
        let error = run(&typed, &mut out, || None, no_code, &stop).unwrap_err();
        assert_eq!(error.code(), "no_checks");
        assert_eq!(out, b"");
    }
}
