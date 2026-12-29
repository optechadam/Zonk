//! What can go wrong in running projects, apart from the blocks and the parts.

use std::time::Duration;

use thiserror::Error;
use zonk_errors::{Kind, Problem};

/// Why running a project failed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RunError {
    /// Another project has a lease on the socket.
    #[error("socket_leased socket={socket} module={module:?} project={project:?}")]
    SocketLeased {
        /// The project that has it.
        project: String,
        /// What is plugged in there.
        module: String,
        /// The socket.
        socket: String,
    },
    /// As many projects as possible are running.
    #[error("too_many_running most={most}")]
    TooManyRunning {
        /// The most projects at once.
        most: usize,
    },
    /// A running project stopped because of a mistake in Zonk.
    #[error("run_broke why=[{why}]")]
    RunBroke {
        /// What broke.
        #[source]
        why: Broke,
    },
    /// The thread that writes the logs couldn't start. It happens as Zonk starts, before any
    /// project runs.
    #[error("log_writer_broke detail={detail:?}")]
    LogWriterBroke {
        /// What the system said.
        detail: String,
    },
}

/// What broke inside Zonk, so a project couldn't go on.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Broke {
    /// The project's thread panicked, with what the panic said.
    #[error("the project's thread panicked: {0}")]
    Panicked(String),
    /// A thread for the project couldn't start, with what the system said.
    #[error("the project's thread couldn't start: {0}")]
    NoThread(String),
    /// There were no random numbers for the project, with what the system said.
    #[error("there were no random numbers: {0}")]
    NoRandom(String),
    /// A run was asked to stop, and hadn't after this long.
    #[error("a run didn't stop within {0:?}")]
    DidntStop(Duration),
}

impl Problem for RunError {
    fn code(&self) -> &'static str {
        match self {
            Self::SocketLeased { .. } => "socket_leased",
            Self::TooManyRunning { .. } => "too_many_running",
            Self::RunBroke { .. } => "run_broke",
            Self::LogWriterBroke { .. } => "log_writer_broke",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::SocketLeased {
                project,
                module,
                socket,
            } => format!(
                "{project} is using the {module} on {socket}. Stop it first, or use another socket."
            ),
            Self::TooManyRunning { most } => {
                format!("{most} projects are running already. Stop one first.")
            }
            Self::RunBroke { .. } => {
                "Something inside me broke, so I stopped this project. Press ZONK! to try again."
                    .into()
            }
            Self::LogWriterBroke { .. } => {
                "Something inside me went wrong, so I couldn't start. Restart the Pi. If it keeps happening, tell your teacher."
                    .into()
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::SocketLeased { .. } | Self::TooManyRunning { .. } => Kind::Clash,
            Self::RunBroke { .. } | Self::LogWriterBroke { .. } => Kind::PiFailed,
        }
    }
}

/// What a panic said, if it said it in words.
pub(crate) fn panic_words(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|words| (*words).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "something that isn't words".into())
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<RunError> {
    zonk_errors::every![RunError:
        SocketLeased {
            project: "Motion alarm".into(),
            module: "distance sensor".into(),
            socket: "D5".into(),
        },
        TooManyRunning { most: 8 },
        RunBroke {
            why: Broke::Panicked("oops".into()),
        },
        LogWriterBroke {
            detail: "no memory".into(),
        },
    ]
}

/// A project name that starts a message, as a kid wrote it.
#[cfg(any(test, feature = "test-fixtures"))]
pub const CHOSEN_NAMES: [&str; 1] = ["Motion alarm"];

#[cfg(test)]
mod tests {
    use zonk_errors::{ZonkError, testing::check_every};

    use super::*;

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &CHOSEN_NAMES);
    }

    #[test]
    fn leases_are_clashes_and_a_broken_run_or_log_writer_is_a_failure_on_the_pi() {
        let kinds: Vec<Kind> = every_error().iter().map(Problem::kind).collect();
        assert_eq!(
            kinds,
            [Kind::Clash, Kind::Clash, Kind::PiFailed, Kind::PiFailed]
        );
    }

    #[test]
    fn a_broken_run_keeps_what_broke() {
        let error = ZonkError::from(RunError::RunBroke {
            why: Broke::DidntStop(Duration::from_secs(5)),
        });
        assert_eq!(
            error.to_string(),
            "run_broke why=[a run didn't stop within 5s]"
        );
        let why = std::error::Error::source(&error).map(ToString::to_string);
        assert_eq!(why.as_deref(), Some("a run didn't stop within 5s"));
        for (broke, words) in [
            (
                Broke::Panicked("oops".into()),
                "the project's thread panicked: oops",
            ),
            (
                Broke::NoThread("no memory".into()),
                "the project's thread couldn't start: no memory",
            ),
            (
                Broke::NoRandom("no device".into()),
                "there were no random numbers: no device",
            ),
        ] {
            assert_eq!(broke.to_string(), words);
        }
    }

    #[test]
    fn a_panic_is_put_in_words() {
        let said: Box<dyn std::any::Any + Send> = Box::new("index out of bounds");
        assert_eq!(panic_words(&*said), "index out of bounds");
        let made: Box<dyn std::any::Any + Send> = Box::new(String::from("made up"));
        assert_eq!(panic_words(&*made), "made up");
        let number: Box<dyn std::any::Any + Send> = Box::new(7);
        assert_eq!(panic_words(&*number), "something that isn't words");
    }
}
