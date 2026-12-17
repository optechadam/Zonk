//! Zonk: block coding for real buttons, buzzers, lights and sensors.

mod hardware_test;
mod name;
mod play;
mod serve;
mod settings;
mod starts;
mod systemd;

use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

use zonk_errors::ZonkError;
use zonk_hat::Hat;

const USAGE: &str = "Try: zonk, zonk serve, zonk run project.json, zonk all-off or zonk test";

fn main() -> ExitCode {
    let words: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match run(&words) {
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
        ["all-off"] => Hat::open()?.all_off(),
        ["serve"] => serve::run(None),
        ["set-name"] => name::run(),
        ["serve", settings] => serve::run(Some(settings)),
        ["run", file] => play::run(file),
        ["test", rest @ ..] => hardware_test::run(rest),
        _ => Err(ZonkError::BadCommand {
            detail: USAGE.into(),
        }),
    }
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
    writeln!(io::stdout(), "{text}").map_err(|error| ZonkError::PrintFailed {
        detail: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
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
        assert!(matches!(result, Err(ZonkError::ProjectUnreadable { .. })));
    }

    #[test]
    fn unknown_commands_explain_themselves() {
        assert_eq!(
            run(&["dance"]),
            Err(ZonkError::BadCommand {
                detail: USAGE.into()
            })
        );
    }
}
