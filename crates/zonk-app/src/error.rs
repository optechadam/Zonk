//! What can go wrong with projects whoever is using them: one page at a time, and starting with
//! the Pi.

use thiserror::Error;
use zonk_errors::{Kind, Problem, ZonkError};

/// An error of the app.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AppError {
    /// Another page is changing this project.
    #[error("open_elsewhere")]
    OpenElsewhere,
    /// A project that starts with the Pi didn't.
    #[error("not_started project={project:?} reason=[{reason}]")]
    NotStarted {
        /// The project's name.
        project: String,
        /// Why it didn't start.
        #[source]
        reason: ZonkError,
    },
    /// Zonk ended badly twice in a row, so it started without the projects that start with the
    /// Pi.
    #[error("starts_skipped projects={projects:?}")]
    StartsSkipped {
        /// The names of the projects, as a sentence lists them.
        projects: String,
    },
    /// An earlier project that starts with the Pi has a socket this one needs.
    #[error("start_clash project={project:?} module={module:?} socket={socket}")]
    StartClash {
        /// The earlier project's name.
        project: String,
        /// The part on the socket.
        module: String,
        /// The socket.
        socket: String,
    },
    /// This project has a socket that a later project that starts with the Pi needs.
    #[error("start_blocked project={project:?} module={module:?} socket={socket}")]
    StartBlocked {
        /// The later project's name.
        project: String,
        /// The part on the socket.
        module: String,
        /// The socket.
        socket: String,
    },
}

impl Problem for AppError {
    fn code(&self) -> &'static str {
        match self {
            Self::OpenElsewhere => "open_elsewhere",
            Self::NotStarted { .. } => "not_started",
            Self::StartsSkipped { .. } => "starts_skipped",
            Self::StartClash { .. } => "start_clash",
            Self::StartBlocked { .. } => "start_blocked",
        }
    }

    fn message(&self) -> String {
        match self {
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
            Self::OpenElsewhere | Self::StartClash { .. } | Self::StartBlocked { .. } => {
                Kind::Clash
            }
            // A project that couldn't start with the Pi failed for the same reason as its cause.
            Self::NotStarted { reason, .. } => reason.kind(),
            Self::StartsSkipped { .. } => Kind::PiFailed,
        }
    }
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<AppError> {
    let socket = || "D5".to_owned();
    zonk_errors::every![AppError:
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
        let not_started = |reason| AppError::NotStarted {
            project: "Doorbell".into(),
            reason,
        };
        let clash = |blocked: bool| {
            let (project, module, socket) = ("Bell".into(), "buzzer".into(), "D5".into());
            if blocked {
                AppError::StartBlocked {
                    project,
                    module,
                    socket,
                }
            } else {
                AppError::StartClash {
                    project,
                    module,
                    socket,
                }
            }
        };
        for (error, kind) in [
            (AppError::OpenElsewhere, Kind::Clash),
            (
                AppError::StartsSkipped {
                    projects: "Doorbell".into(),
                },
                Kind::PiFailed,
            ),
            (clash(false), Kind::Clash),
            (clash(true), Kind::Clash),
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
        let error = ZonkError::from(AppError::NotStarted {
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
