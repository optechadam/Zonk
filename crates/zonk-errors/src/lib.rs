//! The one error type used by every part of Zonk.
//!
//! [`ZonkError::message`] is for the kid. The `Display` text is for the log.
//!
//! Each area has its own error type, in the crate that owns it. Each implements [`Problem`] and
//! travels inside a [`ZonkError`]. The errors no one area owns are here: [`ProjectError`],
//! [`Internal`], and [`CommandError`] for the programs typed in a terminal, beside the pieces
//! those programs share in [`command`].
//!
//! The other sentences people read are in [`words`].

use std::{fmt, sync::Arc};

use thiserror::Error;

pub mod command;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;
pub mod words;

pub use command::CommandError;

/// The most a project's blocks can take, in megabytes, as a student is told.
pub const MOST_PROJECT_MEGABYTES: usize = 1;
/// The most a project's blocks can take, in bytes: what a student can save, what a project that
/// runs can hold, and what a pathway's starter project can bring. More is
/// [`ProjectError::TooBig`].
pub const MOST_PROJECT_BYTES: usize = MOST_PROJECT_MEGABYTES * 1_000_000;

/// What kind of failure an error is. The web server gives each kind its own status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Something to fix in the blocks, a name, a setting or what was asked for.
    Mistake,
    /// What was asked for isn't there.
    Missing,
    /// Something else got there first, such as another page or a running project.
    Clash,
    /// The class code is needed first.
    LoginNeeded,
    /// The Pi is locked, because its settings couldn't be read.
    Locked,
    /// Too many wrong tries, for now.
    TooManyTries,
    /// Something on the Pi itself failed.
    PiFailed,
}

/// What every error says, whichever area it comes from. Its `Display` text is the log text,
/// which starts with its code, and its `source` is the cause.
pub trait Problem: std::error::Error + Send + Sync + 'static {
    /// The short name for this kind of error, such as `sensor_no_echo`. Pages and the log use
    /// it, so it never changes.
    fn code(&self) -> &'static str;
    /// What happened and what to try, in words a 10 year old can read.
    fn message(&self) -> String;
    /// What kind of failure it is.
    fn kind(&self) -> Kind;
}

/// Everything that can go wrong in Zonk: one error from one area, shared cheaply between the
/// threads and pages that see it. The area's error inside keeps its typed fields and its cause.
#[derive(Clone)]
pub struct ZonkError(Arc<dyn Problem>);

impl fmt::Debug for ZonkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, formatter)
    }
}

impl fmt::Display for ZonkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&*self.0, formatter)
    }
}

impl std::error::Error for ZonkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.source()
    }
}

/// Two errors are the same when their codes and log text are, whatever caused them.
impl PartialEq for ZonkError {
    fn eq(&self, other: &Self) -> bool {
        self.0.code() == other.0.code() && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for ZonkError {}

/// Any area's error becomes a `ZonkError` with `?`.
impl<P: Problem> From<P> for ZonkError {
    fn from(problem: P) -> Self {
        Self(Arc::new(problem))
    }
}

impl ZonkError {
    /// The short name for this kind of error, such as `sensor_no_echo`. Pages and the log use
    /// it, so it never changes. It is also the first word of the `Display` text.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.0.code()
    }

    /// What kind of failure it is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.0.kind()
    }

    /// What happened and what to try, in words a 10 year old can read.
    #[must_use]
    pub fn message(&self) -> String {
        self.0.message()
    }

    /// The area's error inside, if it is one of type `P`.
    #[must_use]
    pub fn downcast_ref<P: Problem>(&self) -> Option<&P> {
        let inside: &(dyn std::error::Error + 'static) = &*self.0;
        inside.downcast_ref()
    }
}

/// A project file that can't be used, or that Zonk couldn't read. Both the store, which reads
/// projects, and the engine, which reads what a page sends, find these.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProjectError {
    /// A saved project is damaged.
    #[error("project_unreadable detail={detail:?}")]
    Unreadable {
        /// What was wrong with it.
        detail: String,
    },
    /// A project is over a size limit.
    #[error("project_too_big detail={detail:?}")]
    TooBig {
        /// The limit it passed.
        detail: String,
    },
    /// The thread that reads a project's blocks crashed or couldn't start. Zonk's fault, not
    /// the project's: the file may be fine.
    #[error("project_reader_broke detail={detail:?}")]
    ReaderBroke {
        /// What the crash or the system said, for whoever fixes Zonk.
        detail: String,
    },
}

impl Problem for ProjectError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unreadable { .. } => "project_unreadable",
            Self::TooBig { .. } => "project_too_big",
            Self::ReaderBroke { .. } => "project_reader_broke",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Unreadable { .. } => {
                "I can't read this project. Try going back to an earlier copy.".into()
            }
            Self::TooBig { .. } => {
                "This project is too big for me. Try splitting it into two projects.".into()
            }
            Self::ReaderBroke { .. } => {
                "Something inside me went wrong while reading this project. Try that again. If it keeps happening, tell your teacher."
                    .into()
            }
        }
    }

    /// What a page sends can cause a damaged or too big project: the project needs changing. A
    /// reader that broke is Zonk itself failing.
    fn kind(&self) -> Kind {
        match self {
            Self::Unreadable { .. } | Self::TooBig { .. } => Kind::Mistake,
            Self::ReaderBroke { .. } => Kind::PiFailed,
        }
    }
}

/// Zonk found itself in a state its own code should never reach, such as a sensor giving the
/// wrong kind of reading. A bug in Zonk, never the project's fault.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("internal detail={detail:?}")]
pub struct Internal {
    /// What went wrong, for whoever fixes Zonk.
    pub detail: String,
}

impl Problem for Internal {
    fn code(&self) -> &'static str {
        "internal"
    }

    fn message(&self) -> String {
        "Something inside me went wrong with this block. Press ZONK! to try again.".into()
    }

    /// Nothing a page sends can cause this: Zonk itself failed.
    fn kind(&self) -> Kind {
        Kind::PiFailed
    }
}

/// Every error this crate has, one of each, for the test that checks every area's errors.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<ZonkError> {
    let detail = || "ERRNO 5".to_owned();
    let projects = crate::every![ProjectError:
        Unreadable { detail: detail() },
        TooBig { detail: detail() },
        ReaderBroke { detail: detail() },
    ];
    let mut errors: Vec<ZonkError> = projects.into_iter().map(ZonkError::from).collect();
    errors.push(Internal { detail: detail() }.into());
    let commands = crate::every![CommandError:
        BadCommand {
            hint: "Try: zonk test sockets".into(),
        },
        PrintFailed { detail: detail() },
        PathwayProblems { count: 3 },
    ];
    errors.extend(commands.into_iter().map(ZonkError::from));
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An area's error, as one in another crate would be.
    #[derive(Debug, Error)]
    #[error("sample_failed detail={detail:?}")]
    struct SampleFailed {
        detail: String,
        #[source]
        cause: std::io::Error,
    }

    impl Problem for SampleFailed {
        fn code(&self) -> &'static str {
            "sample_failed"
        }

        fn message(&self) -> String {
            "I couldn't keep that. Try again in a moment.".into()
        }

        fn kind(&self) -> Kind {
            Kind::PiFailed
        }
    }

    fn sample(detail: &str) -> SampleFailed {
        SampleFailed {
            detail: detail.into(),
            cause: std::io::Error::other("no space left"),
        }
    }

    /// Another area's error, to look for the wrong type.
    #[derive(Debug, Error)]
    #[error("other_failed")]
    struct OtherFailed;

    impl Problem for OtherFailed {
        fn code(&self) -> &'static str {
            "other_failed"
        }

        fn message(&self) -> String {
            "Something else went wrong.".into()
        }

        fn kind(&self) -> Kind {
            Kind::Mistake
        }
    }

    /// Passes an area's error on with `?`, as a caller in another area would.
    fn passed_on() -> Result<(), ZonkError> {
        Ok(Err::<(), _>(sample("the card said no"))?)
    }

    #[test]
    fn an_areas_error_says_what_it_says_inside_a_zonk_error() {
        let error = passed_on().unwrap_err();
        assert_eq!(error.code(), "sample_failed");
        assert_eq!(
            error.message(),
            "I couldn't keep that. Try again in a moment."
        );
        assert_eq!(error.kind(), Kind::PiFailed);
        assert_eq!(
            error.to_string(),
            r#"sample_failed detail="the card said no""#
        );
        let cause = std::error::Error::source(&error).map(ToString::to_string);
        assert_eq!(cause.as_deref(), Some("no space left"));
        assert_eq!(
            error
                .downcast_ref::<SampleFailed>()
                .map(|found| found.detail.as_str()),
            Some("the card said no")
        );
        assert!(error.downcast_ref::<OtherFailed>().is_none());
        let other = ZonkError::from(OtherFailed);
        assert_eq!(
            (other.code(), other.message(), other.to_string()),
            (
                "other_failed",
                "Something else went wrong.".into(),
                "other_failed".into()
            )
        );
        assert!(
            ZonkError::from(Internal {
                detail: "bug".into()
            })
            .downcast_ref::<SampleFailed>()
            .is_none()
        );
    }

    #[test]
    fn area_errors_are_the_same_when_their_code_and_log_text_are() {
        let error = ZonkError::from(sample("full"));
        assert_eq!(error.clone(), error);
        assert_eq!(error, ZonkError::from(sample("full")));
        assert_ne!(error, ZonkError::from(sample("gone")));
        assert_ne!(error, ZonkError::from(OtherFailed));
        assert_ne!(
            error,
            ZonkError::from(Internal {
                detail: "full".into()
            })
        );
        assert!(format!("{error:?}").contains("SampleFailed"));
    }

    #[test]
    fn each_error_has_a_kind() {
        for (error, kind) in [
            (
                ZonkError::from(Internal {
                    detail: "bug".into(),
                }),
                Kind::PiFailed,
            ),
            (
                ZonkError::from(ProjectError::TooBig {
                    detail: "1 MB".into(),
                }),
                Kind::Mistake,
            ),
            (
                ZonkError::from(ProjectError::Unreadable {
                    detail: "not JSON".into(),
                }),
                Kind::Mistake,
            ),
            (
                ZonkError::from(ProjectError::ReaderBroke {
                    detail: "the reader crashed: a bug".into(),
                }),
                Kind::PiFailed,
            ),
            (ZonkError::from(OtherFailed), Kind::Mistake),
        ] {
            assert_eq!(error.kind(), kind, "{error}");
        }
    }

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        testing::check_every(&every_error(), &[]);
    }

    #[test]
    fn log_text_keeps_the_detail() {
        let error = ZonkError::from(ProjectError::TooBig {
            detail: "over 1 MB".into(),
        });
        assert_eq!(error.to_string(), r#"project_too_big detail="over 1 MB""#);
        assert_eq!(error.code(), "project_too_big");
        assert_eq!(
            error.downcast_ref(),
            Some(&ProjectError::TooBig {
                detail: "over 1 MB".into()
            })
        );
    }
}
