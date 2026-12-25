//! Zonk: block coding for real buttons, buzzers, lights and sensors.

mod error;
mod hardware_test;
mod lessons;
mod logging;
mod name;
mod options;
mod pathways;
mod play;
mod serve;
mod settings;
mod starts;
mod strip_helper;
mod systemd;

use std::{
    env,
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

use zonk_errors::{CommandError, ZonkError, words};
use zonk_hat::Hat;

use crate::options::Options;

/// Something that can follow `zonk`. The help is made from these, so the two can't drift apart.
struct Command {
    /// What is typed, with what comes after it.
    usage: &'static str,
    /// What it does.
    about: &'static str,
    /// The options it takes, shown under it.
    options: &'static [options::Flag],
    run: fn(&[&str]) -> Result<(), ZonkError>,
}

/// Every command, in the order the help lists them. The first is `zonk` by itself.
const COMMANDS: [Command; 9] = [
    Command {
        usage: "",
        about: words::HELP_ABOUT,
        options: &[],
        run: |_| say(&about()),
    },
    Command {
        usage: "serve",
        about: words::HELP_SERVE,
        options: &options::FLAGS,
        run: |options| serve::run(Options::read(options)?),
    },
    Command {
        usage: "run <project file>",
        about: words::HELP_RUN,
        options: &[],
        run: |words| match words {
            [file] => play::run(file),
            _ => Err(bad_command()),
        },
    },
    Command {
        usage: "test",
        about: words::HELP_TEST,
        options: &[],
        run: hardware_test::run,
    },
    Command {
        usage: "all-off",
        about: words::HELP_ALL_OFF,
        options: &[],
        run: |words| match words {
            [] => Ok(Hat::open()?.all_off()?),
            _ => Err(bad_command()),
        },
    },
    Command {
        usage: "set-name",
        about: words::HELP_SET_NAME,
        options: &[],
        run: |words| match words {
            [] => name::run(),
            _ => Err(bad_command()),
        },
    },
    Command {
        usage: "strip-helper",
        about: words::HELP_STRIP_HELPER,
        options: &[],
        run: |words| match words {
            [] => strip_helper::run(),
            _ => Err(bad_command()),
        },
    },
    Command {
        usage: "lessons check <pathway>",
        about: words::HELP_LESSONS_CHECK,
        options: &lessons::FLAGS,
        run: lessons::run,
    },
    Command {
        usage: "help",
        about: words::HELP_HELP,
        options: &[],
        run: |_| say(&help()),
    },
];

/// Where the help's explanations start.
const ABOUT_AT: usize = 30;

/// What each command and option does, one to a line, made from [`COMMANDS`].
fn help() -> String {
    let mut lines = Vec::new();
    for command in &COMMANDS {
        let typed = format!("zonk {}", command.usage);
        lines.push(format!("{:ABOUT_AT$}{}", typed.trim_end(), command.about));
        for flag in command.options {
            let typed = format!("  {}, {} {}", flag.short, flag.long, flag.value);
            lines.push(format!("{:ABOUT_AT$}{}", typed.trim_end(), flag.about));
        }
    }
    lines.push(String::new());
    lines.push(words::HELP_WITHOUT_OPTIONS.into());
    lines.join("\n")
}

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
    if let [.., "-h" | "--help"] = words {
        return say(&help());
    }
    let (name, rest) = words
        .split_first()
        .map_or(("", words), |(name, rest)| (*name, rest));
    let command = COMMANDS
        .iter()
        .find(|command| command.usage.split(' ').next() == Some(name));
    command.map_or_else(|| Err(bad_command()), |command| (command.run)(rest))
}

fn bad_command() -> ZonkError {
    ZonkError::from(CommandError::BadCommand {
        hint: words::TRY_HELP.into(),
    })
}

/// The words typed after `zonk`. A word that isn't UTF-8, which a Linux file name can be, is a
/// mistake like any other.
fn read_words(words: impl Iterator<Item = OsString>) -> Result<Vec<String>, ZonkError> {
    words
        .map(|word| {
            word.into_string().map_err(|_not_text| {
                ZonkError::from(CommandError::BadCommand {
                    hint: words::WORD_NOT_TEXT.into(),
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
pub(crate) fn say(text: &str) -> Result<(), ZonkError> {
    writeln!(io::stdout(), "{text}").map_err(|error| {
        ZonkError::from(CommandError::PrintFailed {
            detail: error.to_string(),
        })
    })
}

#[cfg(test)]
mod tests {
    use zonk_errors::ProjectError;

    use super::*;

    #[test]
    fn the_help_says_each_command_and_option_word_for_word() {
        let lines = [
            "zonk                          Show the version and license",
            "zonk serve                    Open the editor for web browsers, until Ctrl+C",
            "  -c, --config <file>         Use this settings file, not /etc/zonk/zonk.toml",
            "  -l, --listen <address>      Who can reach it and where: 0.0.0.0:8080, 0.0.0.0 or :8080",
            "  -p, --password              Pick a password that opens the editor. Zonk asks you for it",
            "zonk run <project file>       Run one saved project",
            "zonk test                     Try the parts that are plugged in",
            "zonk all-off                  Turn off everything that is plugged in",
            "zonk set-name                 Give the Pi the name in the teacher's settings. Needs root",
            "zonk strip-helper             Light LED strips for the Zonk service. Needs root",
            "zonk lessons check <pathway>  Check a pathway's zip or folder. Needs no Pi",
            "  -m, --modules <folder>      Also use the module files in this folder",
            "zonk help                     Show this",
            "",
            "Without options, zonk serve uses /etc/zonk/zonk.toml and the class code on the SD card.",
        ];
        assert_eq!(help(), lines.join("\n"));
    }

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
            Some(CommandError::BadCommand { .. })
        ));
    }

    #[test]
    fn unknown_commands_explain_themselves() {
        assert_eq!(
            run(&["dance"]),
            Err(ZonkError::from(CommandError::BadCommand {
                hint: "Try: zonk help".into()
            }))
        );
        let error = run(&["serve", "--port", "80"]).unwrap_err();
        assert!(matches!(
            error.downcast_ref(),
            Some(CommandError::BadCommand { .. })
        ));
    }

    #[test]
    fn each_command_takes_only_the_words_it_needs() {
        for words in [
            &["run"][..],
            &["run", "a.json", "b.json"],
            &["all-off", "now"],
            &["set-name", "pi"],
            &["strip-helper", "now"],
            &["lessons"],
            &["lessons", "look", "week.zip"],
        ] {
            assert_eq!(run(words), Err(bad_command()), "{words:?}");
        }
    }

    #[test]
    fn the_help_lists_every_command_and_option() {
        let help = help();
        for command in &COMMANDS {
            let line = format!("zonk {}", command.usage);
            let listed = help
                .lines()
                .find(|found| found.starts_with(line.trim_end()));
            assert!(
                listed.is_some_and(|found| found.ends_with(command.about)),
                "{line}"
            );
            for flag in command.options {
                let typed = format!("  {}, {}", flag.short, flag.long);
                assert!(help.contains(&typed), "{typed}");
            }
        }
        // Each line's explanation starts in the same place.
        let starts = help
            .lines()
            .filter(|line| line.starts_with("zonk") || line.starts_with("  "));
        assert!(starts.clone().count() > COMMANDS.len());
        assert!(starts.into_iter().all(|line| line.len() > ABOUT_AT
            && line.as_bytes()[ABOUT_AT - 1] == b' '
            && line.as_bytes()[ABOUT_AT] != b' '));
    }

    #[test]
    fn help_is_there_however_it_is_asked_for() {
        for words in [
            &["help"][..],
            &["-h"],
            &["--help"],
            &["serve", "--help"],
            &["test", "-h"],
            &["lessons", "check", "-h"],
            &["lessons", "check", "week.zip", "--help"],
        ] {
            assert_eq!(run(words), Ok(()), "{words:?}");
        }
        let help = help();
        for option in [
            "-c, --config",
            "-l, --listen",
            "-p, --password",
            "zonk serve",
            "zonk run",
            "zonk test",
            "zonk all-off",
            "zonk set-name",
            "zonk lessons check",
            "-m, --modules",
            "zonk strip-helper",
            "zonk help",
        ] {
            assert!(help.contains(option), "{option}");
        }
        assert!(help.lines().all(|line| line.len() <= 90));
    }
}
