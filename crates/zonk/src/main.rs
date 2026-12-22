//! Zonk: block coding for real buttons, buzzers, lights and sensors.

mod error;
mod hardware_test;
mod name;
mod options;
mod play;
mod serve;
mod settings;
mod starts;
mod systemd;

use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

use zonk_errors::ZonkError;
use zonk_hat::Hat;

use crate::{error::ProgramError, options::Options};

const HELP: &str = "\
zonk                          Show the version and license
zonk serve                    Open the editor for web browsers, until Ctrl+C
  -c, --config <file>         Use this settings file, not /etc/zonk/zonk.toml
  -l, --listen <address>      Who can reach it and where: 0.0.0.0:8080, 0.0.0.0 or :8080
  -p, --password              Pick a password that opens the editor. Zonk asks you for it
zonk run <project file>       Run one saved project
zonk test                     Try the parts that are plugged in
zonk all-off                  Turn off everything that is plugged in
zonk set-name                 Give the Pi the name in the teacher's settings. Needs root
zonk help                     Show this

Without options, zonk serve uses /etc/zonk/zonk.toml and the class code on the SD card.";

fn main() -> ExitCode {
    let done = read_words(env::args_os().skip(1)).and_then(|words| {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        run(&words)
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}\n  {error}", error.message());
            ExitCode::FAILURE
        }
    }
}

fn run(words: &[&str]) -> Result<(), ZonkError> {
    match words {
        [] => say(&about()),
        ["all-off"] => Ok(Hat::open()?.all_off()?),
        ["help" | "-h" | "--help"] | ["serve", "-h" | "--help"] => say(HELP),
        ["serve", options @ ..] => serve::run(Options::read(options)?),
        ["set-name"] => name::run(),
        ["run", file] => play::run(file),
        ["test", rest @ ..] => hardware_test::run(rest),
        _ => Err(ZonkError::from(ProgramError::BadCommand {
            hint: "Try: zonk help".into(),
        })),
    }
}

/// The words typed after `zonk`. A word that isn't UTF-8, which a Linux file name can be, is a
/// mistake like any other.
fn read_words(words: impl Iterator<Item = OsString>) -> Result<Vec<String>, ZonkError> {
    words
        .map(|word| {
            word.into_string().map_err(|_not_text| {
                ZonkError::from(ProgramError::BadCommand {
                    hint: "One of the words isn't text I can read. Try: zonk help".into(),
                })
            })
        })
        .collect()
}

/// Version, license and source address of the running program.
fn about() -> String {
    format!(
        "zonk {}\nLicense: {}\nSource: {}",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_LICENSE"),
        env!("CARGO_PKG_REPOSITORY"),
    )
}

/// Prints a line.
fn say(text: &str) -> Result<(), ZonkError> {
    writeln!(io::stdout(), "{text}").map_err(|error| {
        ZonkError::from(ProgramError::PrintFailed {
            detail: error.to_string(),
        })
    })
}

#[cfg(test)]
mod tests {
    use zonk_errors::ProjectError;

    use super::*;

    #[test]
    fn about_names_the_license_and_source() {
        let text = about();
        assert!(text.contains("AGPL-3.0-or-later"));
        assert!(text.contains("https://github.com/optechadam/Zonk"));
    }

    #[test]
    fn a_missing_project_file_is_unreadable() {
        let result = run(&["run", "no-such-project.json"]);
        assert!(matches!(
            result
                .as_ref()
                .map_err(ZonkError::downcast_ref::<ProjectError>),
            Err(Some(ProjectError::Unreadable { .. }))
        ));
    }

    #[test]
    fn words_are_read_unless_one_isnt_text() {
        use std::os::unix::ffi::OsStringExt;

        let typed = ["run", "project.json"].map(OsString::from);
        assert_eq!(
            read_words(typed.into_iter()),
            Ok(vec!["run".to_owned(), "project.json".to_owned()])
        );
        let broken = [OsString::from("run"), OsString::from_vec(vec![0xff])];
        let error = read_words(broken.into_iter()).unwrap_err();
        assert!(matches!(
            error.downcast_ref(),
            Some(ProgramError::BadCommand { .. })
        ));
    }

    #[test]
    fn unknown_commands_explain_themselves() {
        assert_eq!(
            run(&["dance"]),
            Err(ZonkError::from(ProgramError::BadCommand {
                hint: "Try: zonk help".into()
            }))
        );
        let error = run(&["serve", "--port", "80"]).unwrap_err();
        assert!(matches!(
            error.downcast_ref(),
            Some(ProgramError::BadCommand { .. })
        ));
    }

    #[test]
    fn help_is_there_however_it_is_asked_for() {
        for words in [&["help"][..], &["-h"], &["--help"], &["serve", "--help"]] {
            assert_eq!(run(words), Ok(()), "{words:?}");
        }
        for option in [
            "-c, --config",
            "-l, --listen",
            "-p, --password",
            "zonk serve",
            "zonk run",
            "zonk test",
            "zonk all-off",
            "zonk set-name",
            "zonk help",
        ] {
            assert!(HELP.contains(option), "{option}");
        }
        assert!(HELP.lines().all(|line| line.len() <= 90));
    }
}
