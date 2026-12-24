//! What can go wrong in the program itself: the command line, the terminal and the settings.

use thiserror::Error;
use zonk_errors::{Kind, Problem};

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
    /// A typed command wasn't understood.
    #[error("bad_command hint={hint:?}")]
    BadCommand {
        /// What to type instead, shown as it is. Never what the system said.
        hint: String,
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
    /// Text couldn't be shown.
    #[error("print_failed detail={detail:?}")]
    PrintFailed {
        /// What the system reported.
        detail: String,
    },
    /// `zonk lessons check` found problems in a pathway, which it showed already.
    #[error("pathway_problems count={count}")]
    PathwayProblems {
        /// How many.
        count: usize,
    },
    /// The folder of teachers' pathways is there but can't be looked in.
    #[error("pathways_unreadable folder={folder:?} detail={detail:?}")]
    PathwaysUnreadable {
        /// The folder.
        folder: String,
        /// What the system reported.
        detail: String,
    },
}

impl Problem for ProgramError {
    fn code(&self) -> &'static str {
        match self {
            Self::BadSettings { .. } => "bad_settings",
            Self::BadPiName { .. } => "bad_pi_name",
            Self::BadCommand { .. } => "bad_command",
            Self::CtrlCUnavailable { .. } => "ctrl_c_unavailable",
            Self::NoPasswordPrompt { .. } => "no_password_prompt",
            Self::LeftOn => "left_on",
            Self::PrintFailed { .. } => "print_failed",
            Self::PathwaysUnreadable { .. } => "pathways_unreadable",
            Self::PathwayProblems { .. } => "pathway_problems",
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
            Self::BadCommand { hint } => format!("I don't understand that. {hint}"),
            Self::CtrlCUnavailable { .. } => {
                "I couldn't set up Ctrl+C to stop me safely. Try the command again.".into()
            }
            Self::NoPasswordPrompt { .. } => {
                "I can't ask for a password here. Put class_code in settings.toml instead.".into()
            }
            Self::LeftOn => "Something may still be on. Try: zonk all-off".into(),
            Self::PrintFailed { .. } => "I couldn't write in the terminal. Try again.".into(),
            Self::PathwayProblems { count } => {
                let problems = if *count == 1 {
                    "1 problem".to_owned()
                } else {
                    format!("{count} problems")
                };
                format!("I found {problems} in the pathway. Fix them, then check it again.")
            }
            Self::PathwaysUnreadable { folder, .. } => {
                format!(
                    "I can't look in {folder} for pathways. Check the SD card, then restart the Pi."
                )
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::BadCommand { .. } | Self::PathwayProblems { .. } => Kind::Mistake,
            Self::BadSettings { .. }
            | Self::BadPiName { .. }
            | Self::CtrlCUnavailable { .. }
            | Self::NoPasswordPrompt { .. }
            | Self::LeftOn
            | Self::PrintFailed { .. }
            | Self::PathwaysUnreadable { .. } => Kind::PiFailed,
        }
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
            BadCommand {
                hint: "Try: zonk test sockets".into(),
            },
            CtrlCUnavailable { detail: detail() },
            NoPasswordPrompt { detail: detail() },
        LeftOn,
            PrintFailed { detail: detail() },
            PathwaysUnreadable {
                folder: "/boot/firmware/zonk/pathways".into(),
                detail: detail(),
            },
            PathwayProblems { count: 3 },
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
            .chain(shared(zonk_modules::driver_errors()))
            .chain(shared(zonk_engine::every_error()))
            .chain(shared(zonk_store::every_error()))
            .chain(shared(zonk_runner::every_error()))
            .chain(shared(zonk_web::every_error()))
            .chain(shared(every_error()))
            .collect();
        let chosen = [
            &zonk_engine::CHOSEN_NAMES[..],
            &zonk_runner::CHOSEN_NAMES,
            &zonk_web::CHOSEN_NAMES,
        ]
        .concat();
        check_every(&errors, &chosen);
        // Shared 3, hardware 15, modules 1, drivers 1, blocks 48, storage 12, running 3, web 16,
        // program 9.
        assert_eq!(errors.len(), 108);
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
        assert_eq!(quoted.len(), 7, "{quoted:?}");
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
    fn only_a_command_typed_wrong_or_a_pathway_to_fix_is_a_mistake() {
        for error in every_error() {
            let mistake = matches!(
                error,
                ProgramError::BadCommand { .. } | ProgramError::PathwayProblems { .. }
            );
            assert_eq!(error.kind() == Kind::Mistake, mistake, "{error}");
            assert!(mistake || error.kind() == Kind::PiFailed, "{error}");
        }
    }
}
