//! What can go wrong in a program typed in a terminal, `zonk`, `zonk-lessons` or
//! `zonk-pi-test`, and the small pieces all three share. Each program keeps its own commands and
//! its own words.

use std::{ffi::OsString, io::Write, process::ExitCode};

use thiserror::Error;

use crate::{Kind, Problem, ZonkError};

/// Why a typed command couldn't do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommandError {
    /// A typed command wasn't understood.
    #[error("bad_command hint={hint:?}")]
    BadCommand {
        /// What to type instead, shown as it is. Never what the system said.
        hint: String,
    },
    /// Text couldn't be shown.
    #[error("print_failed detail={detail:?}")]
    PrintFailed {
        /// What the system reported.
        detail: String,
    },
    /// Checking a pathway found problems, which were shown already.
    #[error("pathway_problems count={count}")]
    PathwayProblems {
        /// How many.
        count: usize,
    },
}

impl Problem for CommandError {
    fn code(&self) -> &'static str {
        match self {
            Self::BadCommand { .. } => "bad_command",
            Self::PrintFailed { .. } => "print_failed",
            Self::PathwayProblems { .. } => "pathway_problems",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::BadCommand { hint } => format!("I don't understand that. {hint}"),
            Self::PrintFailed { .. } => "I couldn't write in the terminal. Try again.".into(),
            Self::PathwayProblems { count } => {
                let problems = if *count == 1 {
                    "1 problem".to_owned()
                } else {
                    format!("{count} problems")
                };
                format!("I found {problems} in the pathway. Fix them, then check it again.")
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::BadCommand { .. } | Self::PathwayProblems { .. } => Kind::Mistake,
            Self::PrintFailed { .. } => Kind::PiFailed,
        }
    }
}

/// A command typed wrong, with `hint`: what to type instead.
#[must_use]
pub fn wrong(hint: impl Into<String>) -> ZonkError {
    CommandError::BadCommand { hint: hint.into() }.into()
}

/// The words typed after a program's name. A word that isn't text, which a file name can be, is
/// a mistake like any other, and `not_text` says what to type instead.
///
/// # Errors
///
/// [`CommandError::BadCommand`] with `not_text` if a word isn't text.
pub fn read_words(
    typed: impl IntoIterator<Item = OsString>,
    not_text: &str,
) -> Result<Vec<String>, ZonkError> {
    typed
        .into_iter()
        .map(|word| word.into_string().map_err(|_not_text| wrong(not_text)))
        .collect()
}

/// Writes a line to `out`, and sends it on at once.
///
/// # Errors
///
/// [`CommandError::PrintFailed`] if it can't be written.
pub fn say(out: &mut impl Write, text: &str) -> Result<(), ZonkError> {
    let written = writeln!(out, "{text}").and_then(|()| out.flush());
    written.map_err(|error| {
        CommandError::PrintFailed {
            detail: error.to_string(),
        }
        .into()
    })
}

/// The program called `program`, with Zonk's version, license and source address, a line each.
#[must_use]
pub fn about(program: &str) -> String {
    format!(
        "{program} {}\nLicense: {}\nSource: {}",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_LICENSE"),
        env!("CARGO_PKG_REPOSITORY"),
    )
}

/// One line of a program's help: what is `typed`, then what it does, starting at `about_at`
/// so that each line's explanation starts in the same place.
#[must_use]
pub fn help_line(typed: &str, about: &str, about_at: usize) -> String {
    format!("{:about_at$}{about}", typed.trim_end())
}

/// What a program writes as it ends with `error`: the message to read, then the log text under
/// it.
#[must_use]
pub fn last_words(error: &ZonkError) -> String {
    format!("{}\n  {error}", error.message())
}

/// Ends a program: well if it is done, or with its error written out and a failure.
pub fn end(done: Result<(), ZonkError>) -> ExitCode {
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", last_words(&error));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[test]
    fn a_command_typed_wrong_or_a_pathway_to_fix_is_a_mistake() {
        let hint = CommandError::BadCommand {
            hint: "Try: zonk help".into(),
        };
        assert_eq!(hint.message(), "I don't understand that. Try: zonk help");
        assert_eq!(hint.kind(), Kind::Mistake);
        let one = CommandError::PathwayProblems { count: 1 };
        assert_eq!(
            one.message(),
            "I found 1 problem in the pathway. Fix them, then check it again."
        );
        assert_eq!(one.kind(), Kind::Mistake);
        let print = CommandError::PrintFailed {
            detail: "closed".into(),
        };
        assert_eq!(print.kind(), Kind::PiFailed);
    }

    #[test]
    fn words_are_read_unless_one_isnt_text() {
        let typed = ["check", "week.zip"].map(OsString::from);
        assert_eq!(
            read_words(typed, "Try: zonk help"),
            Ok(vec!["check".to_owned(), "week.zip".to_owned()])
        );
        assert_eq!(read_words([], "Try: zonk help"), Ok(vec![]));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;

            for not_text in ["Try: zonk help", "Try: zonk-lessons help"] {
                let broken = [OsString::from("check"), OsString::from_vec(vec![0xff])];
                assert_eq!(read_words(broken, not_text), Err(wrong(not_text)));
            }
        }
    }

    /// Output that can't be written to, or can be written to and not sent on.
    struct Closed {
        written: bool,
    }

    impl Write for Closed {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.written {
                Ok(bytes.len())
            } else {
                Err(io::Error::other("closed"))
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("not sent"))
        }
    }

    #[test]
    fn a_line_is_written_with_its_end_or_is_a_problem() {
        let mut out = Vec::new();
        say(&mut out, "One").unwrap();
        say(&mut out, "").unwrap();
        assert_eq!(out, b"One\n\n");
        for (written, detail) in [(false, "closed"), (true, "not sent")] {
            assert_eq!(
                say(&mut Closed { written }, "One"),
                Err(CommandError::PrintFailed {
                    detail: detail.into()
                }
                .into())
            );
        }
    }

    #[test]
    fn about_names_the_program_version_license_and_source() {
        assert_eq!(
            about("zonk-lessons"),
            format!(
                "zonk-lessons {}\nLicense: AGPL-3.0-or-later\nSource: https://github.com/optechadam/Zonk",
                env!("CARGO_PKG_VERSION")
            )
        );
    }

    #[test]
    fn each_line_of_help_starts_its_explanation_in_the_same_place() {
        assert_eq!(help_line("zonk ", "Show this", 8), "zonk    Show this");
        assert_eq!(help_line("  -m", "Modules", 6), "  -m  Modules");
        // Typed words as long as the space run straight into what they do.
        assert_eq!(help_line("zonk help", "Show this", 4), "zonk helpShow this");
    }

    #[test]
    fn a_program_ends_with_its_message_then_the_log_text() {
        let error = wrong("Try: zonk help");
        assert_eq!(
            last_words(&error),
            "I don't understand that. Try: zonk help\n  bad_command hint=\"Try: zonk help\""
        );
        assert_eq!(end(Ok(())), ExitCode::SUCCESS);
        assert_eq!(end(Err(error)), ExitCode::FAILURE);
    }
}
