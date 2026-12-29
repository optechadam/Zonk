//! What can go wrong in the program itself: Ctrl+C, asking for a password and the settings.
//! A command typed wrong is a [`zonk_errors::CommandError`].

use std::process::ExitCode;

use thiserror::Error;
use zonk_errors::{Kind, Problem, ZonkError};

/// The exit code for settings that can't be used, as in `sysexits.h`. systemd doesn't start Zonk
/// again after it, because the same mistake would only end it again.
const SETTINGS_UNUSABLE: u8 = 78;

/// Why a command ended badly. It decides the exit code that systemd sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The options or the machine's settings can't be used. Starting again can't help until
    /// someone changes them.
    Settings(ZonkError),
    /// Anything else, which starting again may cure.
    Other(ZonkError),
}

impl Failure {
    /// What went wrong.
    pub const fn error(&self) -> &ZonkError {
        match self {
            Self::Settings(error) | Self::Other(error) => error,
        }
    }

    /// The code the program exits with.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Self::Settings(_) => ExitCode::from(SETTINGS_UNUSABLE),
            Self::Other(_) => ExitCode::FAILURE,
        }
    }
}

impl From<ZonkError> for Failure {
    fn from(error: ZonkError) -> Self {
        Self::Other(error)
    }
}

/// Why the program couldn't do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProgramError {
    /// A settings file has a mistake in it.
    #[error("bad_settings file={file:?} detail={detail:?}")]
    BadSettings {
        /// The file.
        file: String,
        /// What to fix.
        detail: String,
    },
    /// The Pi's name in the settings can't be used on a network.
    #[error("bad_pi_name name={name:?}")]
    BadPiName {
        /// The name.
        name: String,
    },
    /// One of the other names for the Pi in the machine's settings is one no network could give it.
    #[error("bad_host_name name={name:?}")]
    BadHostName {
        /// The name, as the settings have it.
        name: String,
    },
    /// Ctrl+C couldn't be set up to stop Zonk safely.
    #[error("ctrl_c_unavailable detail={detail:?}")]
    CtrlCUnavailable {
        /// What the system said.
        detail: String,
    },
    /// There was no terminal to ask for a password in.
    #[error("no_password_prompt detail={detail:?}")]
    NoPasswordPrompt {
        /// What the system said.
        detail: String,
    },
    /// A project run in the terminal ended, but something it turned on may still be on. What
    /// couldn't be turned off was shown already.
    #[error("left_on")]
    LeftOn,
}

impl Problem for ProgramError {
    fn code(&self) -> &'static str {
        match self {
            Self::BadSettings { .. } => "bad_settings",
            Self::BadPiName { .. } => "bad_pi_name",
            Self::BadHostName { .. } => "bad_host_name",
            Self::CtrlCUnavailable { .. } => "ctrl_c_unavailable",
            Self::NoPasswordPrompt { .. } => "no_password_prompt",
            Self::LeftOn => "left_on",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::BadSettings { file, .. } => {
                format!("I can't read the settings in {file}. Ask your teacher to check them.")
            }
            Self::BadPiName { name } => format!(
                "I can't use {name} as this Pi's name. Try letters, numbers and dashes, like zonk-07."
            ),
            Self::BadHostName { name } => format!(
                "I can't use \"{name}\" as another name for this Pi. Try letters, numbers, dashes and dots, like zonk-07.lan."
            ),
            Self::CtrlCUnavailable { .. } => {
                "I couldn't set up Ctrl+C to stop me safely. Try the command again.".into()
            }
            Self::NoPasswordPrompt { .. } => {
                "I can't ask for a password here. Put class_code in settings.toml instead.".into()
            }
            Self::LeftOn => "Something may still be on. Try: zonk all-off".into(),
        }
    }

    /// Each is something on the Pi to fix, not in what was typed.
    fn kind(&self) -> Kind {
        Kind::PiFailed
    }
}

#[cfg(test)]
mod tests {
    use zonk_errors::{ZonkError, testing::check_every};

    use super::*;

    fn every_error() -> Vec<ProgramError> {
        let detail = || "ERRNO 5".to_owned();
        zonk_errors::every![ProgramError:
            BadSettings {
                file: "settings.toml".into(),
                detail: detail(),
            },
            BadPiName {
                name: "Ms. Lee's Pi".into(),
            },
            BadHostName {
                name: "zonk 07.lan".into(),
            },
            CtrlCUnavailable { detail: detail() },
            NoPasswordPrompt { detail: detail() },
        LeftOn,
        ]
    }

    /// Turns one area's errors into `ZonkError`s.
    fn shared<P: Problem>(errors: Vec<P>) -> impl Iterator<Item = ZonkError> {
        errors.into_iter().map(ZonkError::from)
    }

    /// Every error in Zonk, from every area: no two areas share a code, and every message is
    /// short and plain.
    #[test]
    fn every_area_together_has_its_own_codes_and_short_plain_messages() {
        let errors: Vec<ZonkError> = zonk_errors::every_error()
            .into_iter()
            .chain(shared(zonk_board::every_error()))
            .chain(shared(zonk_modules::every_error()))
            .chain(shared(zonk_engine::every_error()))
            .chain(shared(zonk_store::every_error()))
            .chain(shared(zonk_runner::every_error()))
            .chain(shared(zonk_app::every_error()))
            .chain(shared(zonk_web::every_error()))
            .chain(shared(zonk_pathways::every_error()))
            .chain(shared(every_error()))
            .collect();
        let chosen = [
            &zonk_engine::CHOSEN_NAMES[..],
            &zonk_runner::CHOSEN_NAMES,
            &zonk_app::CHOSEN_NAMES,
        ]
        .concat();
        check_every(&errors, &chosen);
        // Shared 6, hardware 15, modules 1, blocks 52, storage 13, running 3, app 5, web 10,
        // pathways 4, program 6.
        assert_eq!(errors.len(), 115);
        // What each driver's blocks say before anything is sent shares one of those codes, and
        // has its own words.
        for error in shared(zonk_modules::driver_errors()) {
            assert_eq!(error.code(), "not_sent_yet");
            zonk_errors::testing::check_plain(&error.message(), &chosen);
        }
    }

    /// The teacher guide's table of list messages says each one as Zonk does.
    #[test]
    fn the_teacher_guide_quotes_messages_about_lists_as_zonk_says_them() {
        let guide = include_str!("../../../docs/teacher-guide.md");
        let said: Vec<String> = zonk_engine::every_error()
            .iter()
            .map(Problem::message)
            .collect();
        let section = guide.split("### Lists and for loops").nth(1).unwrap();
        let section = section.split("\n## ").next().unwrap();
        let quoted: Vec<&str> = section
            .lines()
            .filter_map(|line| {
                line.strip_prefix("| ")?
                    .strip_suffix(" |")?
                    .split_once(" | ")
            })
            .map(|(_, message)| message)
            .filter(|message| *message != "What Zonk says")
            .collect();
        assert_eq!(quoted.len(), 9, "{quoted:?}");
        for message in quoted {
            assert!(said.iter().any(|real| real == message), "{message}");
        }
    }

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &[]);
    }

    #[test]
    fn only_unusable_settings_exit_with_their_own_code() {
        let error = ZonkError::from(ProgramError::LeftOn);
        let settings = Failure::Settings(error.clone());
        assert_eq!(settings.exit_code(), ExitCode::from(78));
        assert_eq!(settings.error(), &error);
        let other = Failure::from(error.clone());
        assert_eq!(other, Failure::Other(error.clone()));
        assert_eq!(other.exit_code(), ExitCode::FAILURE);
        assert_eq!(other.error(), &error);
    }

    #[test]
    fn every_program_error_is_a_failure_on_the_pi() {
        for error in every_error() {
            assert_eq!(error.kind(), Kind::PiFailed, "{error}");
        }
    }
}
