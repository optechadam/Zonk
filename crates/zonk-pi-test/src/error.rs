//! What can go wrong while checking a Pi from another computer. A command typed wrong, or a
//! terminal that can't be written to, is a [`zonk_errors::CommandError`].

use thiserror::Error;
use zonk_errors::{Kind, Problem};

/// Why the checks couldn't be read or run.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PiTestError {
    /// The folder of checks has no check in it, or can't be looked in.
    #[error("no_checks folder={folder:?} detail={detail:?}")]
    NoChecks {
        /// The folder.
        folder: String,
        /// What the system said, if it said anything.
        detail: String,
    },
    /// A check's `check.toml` can't be used.
    #[error("check_unreadable check={check:?} detail={detail:?}")]
    CheckUnreadable {
        /// The check's folder.
        check: String,
        /// What to fix.
        detail: String,
    },
    /// A check's `project.json` is missing or isn't a saved project.
    #[error("check_project_unreadable check={check:?} detail={detail:?}")]
    ProjectUnreadable {
        /// The check's folder.
        check: String,
        /// What was wrong with it.
        detail: String,
    },
    /// Nothing answers at the Pi's address.
    #[error("pi_unreachable address={address:?} detail={detail:?}")]
    PiUnreachable {
        /// The address that was tried.
        address: String,
        /// What the system said.
        detail: String,
    },
    /// Something answered, but not as Zonk does.
    #[error("pi_odd_answer asked={asked:?} detail={detail:?}")]
    OddAnswer {
        /// What was asked for.
        asked: String,
        /// What was wrong with the answer.
        detail: String,
    },
    /// Zonk said no.
    #[error("pi_refused asked={asked:?} code={code:?} said={message:?}")]
    Refused {
        /// What was asked for.
        asked: String,
        /// Zonk's short name for why.
        code: String,
        /// Why, in Zonk's own words.
        message: String,
    },
    /// The Pi lets nobody in, because its settings can't be read.
    #[error("pi_locked")]
    PiLocked,
    /// The Pi asks for a class code, and there is no way to get one.
    #[error("no_class_code detail={detail:?}")]
    NoClassCode {
        /// What the system said.
        detail: String,
    },
    /// Ctrl+C couldn't be set up to clean up first.
    #[error("ctrl_c_not_set detail={detail:?}")]
    CtrlCNotSet {
        /// What the system said.
        detail: String,
    },
    /// Some checks didn't pass. The report said which.
    #[error("checks_not_passed count={count}")]
    ChecksNotPassed {
        /// How many.
        count: usize,
    },
    /// Ctrl+C ended the checks before the last one.
    #[error("checks_cut_short")]
    CutShort,
}

impl Problem for PiTestError {
    fn code(&self) -> &'static str {
        match self {
            Self::NoChecks { .. } => "no_checks",
            Self::CheckUnreadable { .. } => "check_unreadable",
            Self::ProjectUnreadable { .. } => "check_project_unreadable",
            Self::PiUnreachable { .. } => "pi_unreachable",
            Self::OddAnswer { .. } => "pi_odd_answer",
            Self::Refused { .. } => "pi_refused",
            Self::PiLocked => "pi_locked",
            Self::NoClassCode { .. } => "no_class_code",
            Self::CtrlCNotSet { .. } => "ctrl_c_not_set",
            Self::ChecksNotPassed { .. } => "checks_not_passed",
            Self::CutShort => "checks_cut_short",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::NoChecks { folder, .. } => format!(
                "I found no checks in {folder}. A check is a folder with check.toml and project.json."
            ),
            Self::CheckUnreadable { check, .. } => {
                format!("I can't use check.toml in {check}. The line below says what to fix.")
            }
            Self::ProjectUnreadable { check, .. } => format!(
                "I can't use project.json in {check}. Save the project's blocks from the editor there."
            ),
            Self::PiUnreachable { address, .. } => format!(
                "I can't reach the Pi at {address}. Is it on, and is this computer on the same network?"
            ),
            Self::OddAnswer { .. } => {
                "The Pi answered in a way I don't know. Check the address, and that its Zonk is new enough.".into()
            }
            Self::Refused { message, .. } => message.clone(),
            Self::PiLocked => {
                "This Pi lets nobody in, because it can't read its settings. Fix settings.toml on it first.".into()
            }
            Self::NoClassCode { .. } => {
                "I can't ask for the class code here. Put it in ZONK_CLASS_CODE, then try again.".into()
            }
            Self::CtrlCNotSet { .. } => {
                "I couldn't set up Ctrl+C to clean up after me. Try the command again.".into()
            }
            Self::ChecksNotPassed { count } => {
                let checks = if *count == 1 {
                    "1 check".to_owned()
                } else {
                    format!("{count} checks")
                };
                format!("{checks} did not pass. The report above says what Zonk did.")
            }
            Self::CutShort => {
                "I stopped before the last check, because Ctrl+C was pressed. Run it again for the rest.".into()
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::NoChecks { .. }
            | Self::CheckUnreadable { .. }
            | Self::ProjectUnreadable { .. }
            | Self::Refused { .. }
            | Self::ChecksNotPassed { .. }
            | Self::CutShort => Kind::Mistake,
            Self::PiLocked => Kind::Locked,
            Self::NoClassCode { .. } => Kind::LoginNeeded,
            Self::PiUnreachable { .. } | Self::OddAnswer { .. } | Self::CtrlCNotSet { .. } => {
                Kind::PiFailed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use zonk_errors::{ZonkError, testing::check_every};

    use super::*;

    fn every_error() -> Vec<PiTestError> {
        let detail = || "ERRNO 5".to_owned();
        zonk_errors::every![PiTestError:
            NoChecks { folder: "checks".into(), detail: detail() },
            CheckUnreadable { check: "checks/led".into(), detail: detail() },
            ProjectUnreadable { check: "checks/led".into(), detail: detail() },
            PiUnreachable { address: "zonk.local".into(), detail: detail() },
            OddAnswer { asked: "GET /api/hello".into(), detail: detail() },
            Refused {
                asked: "POST /api/login".into(),
                code: "wrong_code".into(),
                message: "That isn't the class code. Check it and try again.".into(),
            },
            PiLocked,
            NoClassCode { detail: detail() },
            CtrlCNotSet { detail: detail() },
            ChecksNotPassed { count: 2 },
            CutShort,
        ]
    }

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &[]);
        assert_eq!(errors.len(), 11);
    }

    #[test]
    fn a_refusal_says_what_zonk_said_and_the_count_of_checks_is_in_words() {
        let refused = PiTestError::Refused {
            asked: "POST /api/projects/a/run".into(),
            code: "socket_leased".into(),
            message: "Alarm is using D16.".into(),
        };
        assert_eq!(refused.message(), "Alarm is using D16.");
        assert_eq!(
            refused.to_string(),
            "pi_refused asked=\"POST /api/projects/a/run\" code=\"socket_leased\" said=\"Alarm is using D16.\""
        );
        let one = PiTestError::ChecksNotPassed { count: 1 };
        assert_eq!(
            one.message(),
            "1 check did not pass. The report above says what Zonk did."
        );
        let two = PiTestError::ChecksNotPassed { count: 2 };
        assert!(two.message().starts_with("2 checks did not pass."));
    }

    #[test]
    fn each_error_is_of_the_kind_that_fits_it() {
        for error in every_error() {
            let wanted = match error.code() {
                "pi_locked" => Kind::Locked,
                "no_class_code" => Kind::LoginNeeded,
                "pi_unreachable" | "pi_odd_answer" | "ctrl_c_not_set" => Kind::PiFailed,
                _ => Kind::Mistake,
            };
            assert_eq!(error.kind(), wanted, "{error}");
        }
    }
}
