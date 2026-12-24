//! What can go wrong in the web server: logging in, one page at a time and starting with the Pi.

use thiserror::Error;
use zonk_errors::{Kind, Problem, ZonkError};

/// Why the web server refused or failed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WebError {
    /// The settings can't be read, so nobody knows whether there is a class code.
    #[error("class_code_unknown")]
    ClassCodeUnknown,
    /// The class code was wrong.
    #[error("wrong_code")]
    WrongCode,
    /// Too many wrong class codes in a row.
    #[error("too_many_guesses seconds={seconds}")]
    TooManyGuesses {
        /// How long to wait.
        seconds: u64,
    },
    /// The page needs the class code first.
    #[error("not_logged_in")]
    NotLoggedIn,
    /// A web request that the editor would never send.
    #[error("bad_request detail={detail:?}")]
    BadRequest {
        /// What was wrong with it.
        detail: String,
    },
    /// The web page can't be served.
    #[error("web_unavailable port={port} detail={detail:?}")]
    WebUnavailable {
        /// The port it should be on.
        port: u16,
        /// What the system reported.
        detail: String,
    },
    /// Another page is editing the project.
    #[error("open_elsewhere")]
    OpenElsewhere,
    /// A project couldn't start when the Pi turned on.
    #[error("not_started project={project:?} reason=[{reason}]")]
    NotStarted {
        /// The project.
        project: String,
        /// Why not.
        #[source]
        reason: ZonkError,
    },
    /// Nothing was started with the Pi, because Zonk had just ended twice by itself.
    #[error("starts_skipped projects={projects:?}")]
    StartsSkipped {
        /// The projects that would have started.
        projects: String,
    },
    /// Two projects that start with the Pi need the same socket.
    #[error("start_clash project={project:?} module={module:?} socket={socket}")]
    StartClash {
        /// The project that gets it.
        project: String,
        /// What is plugged in there.
        module: String,
        /// The socket.
        socket: String,
    },
    /// A project that starts with the Pi uses a socket that a later one needs too.
    #[error("start_blocked project={project:?} module={module:?} socket={socket}")]
    StartBlocked {
        /// The project that won't start.
        project: String,
        /// What is plugged in there.
        module: String,
        /// The socket.
        socket: String,
    },
}

impl Problem for WebError {
    fn code(&self) -> &'static str {
        match self {
            Self::ClassCodeUnknown => "class_code_unknown",
            Self::WrongCode => "wrong_code",
            Self::TooManyGuesses { .. } => "too_many_guesses",
            Self::NotLoggedIn => "not_logged_in",
            Self::BadRequest { .. } => "bad_request",
            Self::WebUnavailable { .. } => "web_unavailable",
            Self::OpenElsewhere => "open_elsewhere",
            Self::NotStarted { .. } => "not_started",
            Self::StartsSkipped { .. } => "starts_skipped",
            Self::StartClash { .. } => "start_clash",
            Self::StartBlocked { .. } => "start_blocked",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::ClassCodeUnknown => {
                "I can't read this Pi's settings, so I'm locked. Ask your teacher to fix them."
                    .into()
            }
            Self::WrongCode => "That isn't the class code. Check it and try again.".into(),
            Self::TooManyGuesses { seconds } => {
                format!("That's a lot of tries. Wait {seconds} seconds, then try again.")
            }
            Self::NotLoggedIn => "Type the class code first.".into(),
            Self::BadRequest { .. } => "I didn't understand this page. Refresh it.".into(),
            Self::WebUnavailable { port, .. } => {
                format!("I can't put the editor on port {port}. Something else may be using it.")
            }
            Self::OpenElsewhere => {
                "This project is open somewhere else. You can look, or take over.".into()
            }
            Self::NotStarted { project, reason } => {
                format!("I couldn't start {project}. {}", reason.message())
            }
            Self::StartsSkipped { projects } => format!(
                "I stopped by surprise twice, so I didn't start {projects}. Try them one at a time."
            ),
            Self::StartClash {
                project,
                module,
                socket,
            } => format!(
                "{project} starts first and uses the {module} on {socket}. Only one of them can have it."
            ),
            Self::StartBlocked {
                project,
                module,
                socket,
            } => format!(
                "{project} also starts with the Pi and needs the {module} on {socket}, so it won't start."
            ),
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::NotLoggedIn | Self::WrongCode => Kind::LoginNeeded,
            Self::ClassCodeUnknown => Kind::Locked,
            Self::TooManyGuesses { .. } => Kind::TooManyTries,
            Self::OpenElsewhere | Self::StartClash { .. } | Self::StartBlocked { .. } => {
                Kind::Clash
            }
            // A project that couldn't start with the Pi failed for the same reason as its cause.
            Self::NotStarted { reason, .. } => reason.kind(),
            Self::WebUnavailable { .. } | Self::StartsSkipped { .. } => Kind::PiFailed,
            Self::BadRequest { .. } => Kind::Mistake,
        }
    }
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<WebError> {
    let socket = || "D5".to_owned();
    zonk_errors::every![WebError:
        ClassCodeUnknown,
        WrongCode,
        TooManyGuesses { seconds: 30 },
        NotLoggedIn,
        BadRequest {
            detail: "ERRNO 5".into(),
        },
        WebUnavailable {
            port: 80,
            detail: "ERRNO 98".into(),
        },
        OpenElsewhere,
        NotStarted {
            project: "Motion alarm".into(),
            reason: zonk_store::StoreError::NeverRun.into(),
        },
        StartsSkipped {
            projects: "Motion alarm and Doorbell".into(),
        },
        StartClash {
            project: "motion alarm".into(),
            module: "distance sensor".into(),
            socket: socket(),
        },
        StartBlocked {
            project: "doorbell".into(),
            module: "buzzer".into(),
            socket: socket(),
        },
    ]
}

/// Project names that start a message, written in lowercase as a kid may write them.
#[cfg(any(test, feature = "test-fixtures"))]
pub const CHOSEN_NAMES: [&str; 2] = ["motion alarm", "doorbell"];

#[cfg(test)]
mod tests {
    use zonk_board::HardwareError;
    use zonk_errors::testing::check_every;
    use zonk_store::StoreError;

    use super::*;

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &CHOSEN_NAMES);
    }

    #[test]
    fn each_error_has_a_kind() {
        let not_started = |reason| WebError::NotStarted {
            project: "Doorbell".into(),
            reason,
        };
        for (error, kind) in [
            (WebError::NotLoggedIn, Kind::LoginNeeded),
            (WebError::WrongCode, Kind::LoginNeeded),
            (WebError::ClassCodeUnknown, Kind::Locked),
            (WebError::TooManyGuesses { seconds: 30 }, Kind::TooManyTries),
            (WebError::OpenElsewhere, Kind::Clash),
            (
                WebError::StartsSkipped {
                    projects: "Doorbell".into(),
                },
                Kind::PiFailed,
            ),
            (
                WebError::WebUnavailable {
                    port: 80,
                    detail: "taken".into(),
                },
                Kind::PiFailed,
            ),
            (
                WebError::BadRequest {
                    detail: "odd".into(),
                },
                Kind::Mistake,
            ),
            (
                not_started(
                    HardwareError::SocketBusy {
                        socket: "D5".into(),
                    }
                    .into(),
                ),
                Kind::Clash,
            ),
            (not_started(StoreError::NeverRun.into()), Kind::Mistake),
        ] {
            assert_eq!(error.kind(), kind, "{error}");
        }
    }

    #[test]
    fn a_project_that_didnt_start_says_why_and_keeps_the_cause() {
        let error = ZonkError::from(WebError::NotStarted {
            project: "Doorbell".into(),
            reason: StoreError::NeverRun.into(),
        });
        assert_eq!(
            error.message(),
            "I couldn't start Doorbell. Press ZONK! on this project once, so I know which \
             version to start."
        );
        assert_eq!(
            error.to_string(),
            r#"not_started project="Doorbell" reason=[never_run]"#
        );
        let cause = std::error::Error::source(&error).map(ToString::to_string);
        assert_eq!(cause.as_deref(), Some("never_run"));
    }
}
