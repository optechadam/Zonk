//! The one error type used by every part of Zonk.
//!
//! [`ZonkError::message`] is for the kid. The `Display` text is for the log.
//!
//! Errors are moving out of [`ZonkError`]'s own list into one type for each area, in the crate
//! that owns it. Each implements [`Problem`] and travels inside [`ZonkError::Area`].

use std::{fmt, sync::Arc};

use thiserror::Error;

#[cfg(any(test, feature = "test-fixtures"))]
pub mod testing;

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

/// An error from one area, shared cheaply between the threads and pages that see it.
#[derive(Clone)]
pub struct AreaError(Arc<dyn Problem>);

impl fmt::Debug for AreaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, formatter)
    }
}

impl fmt::Display for AreaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&*self.0, formatter)
    }
}

impl std::error::Error for AreaError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.0.source()
    }
}

/// Two errors are the same when their codes and log text are, whatever caused them.
impl PartialEq for AreaError {
    fn eq(&self, other: &Self) -> bool {
        self.0.code() == other.0.code() && self.0.to_string() == other.0.to_string()
    }
}

impl Eq for AreaError {}

/// Everything that can go wrong in Zonk.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ZonkError {
    /// A saved project is damaged.
    #[error("project_unreadable detail={detail:?}")]
    ProjectUnreadable {
        /// What was wrong with it.
        detail: String,
    },
    /// A project is over a size limit.
    #[error("project_too_big detail={detail:?}")]
    ProjectTooBig {
        /// The limit it passed.
        detail: String,
    },
    /// Zonk found itself in a state its own code should never reach, such as a sensor giving the
    /// wrong kind of reading. A bug in Zonk, never the project's fault.
    #[error("internal detail={detail:?}")]
    Internal {
        /// What went wrong, for whoever fixes Zonk.
        detail: String,
    },
    /// An error from one area, with its own type.
    #[error(transparent)]
    Area(AreaError),
}

/// Any area's error becomes a `ZonkError` with `?`.
impl<P: Problem> From<P> for ZonkError {
    fn from(problem: P) -> Self {
        Self::Area(AreaError(Arc::new(problem)))
    }
}

impl ZonkError {
    /// The short name for this kind of error, such as `sensor_no_echo`. Pages and the log use
    /// it, so it never changes. It is also the first word of the `Display` text.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Area(area) => area.0.code(),
            Self::ProjectUnreadable { .. } => "project_unreadable",
            Self::ProjectTooBig { .. } => "project_too_big",
            Self::Internal { .. } => "internal",
        }
    }

    /// What kind of failure it is.
    #[must_use]
    pub fn kind(&self) -> Kind {
        match self {
            Self::Area(area) => area.0.kind(),
            // Nothing a page sends can cause this: Zonk itself failed.
            Self::Internal { .. } => Kind::PiFailed,
            // What a page sends can cause these: the project needs changing.
            Self::ProjectUnreadable { .. } | Self::ProjectTooBig { .. } => Kind::Mistake,
        }
    }

    /// The area's error inside, if it is one of type `P`.
    #[must_use]
    pub fn downcast_ref<P: Problem>(&self) -> Option<&P> {
        let Self::Area(area) = self else {
            return None;
        };
        let inside: &(dyn std::error::Error + 'static) = &*area.0;
        inside.downcast_ref()
    }

    /// What happened and what to try, in words a 10 year old can read.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Area(area) => area.0.message(),
            Self::ProjectUnreadable { .. } => {
                "I can't read this project. Try going back to an earlier copy.".into()
            }
            Self::ProjectTooBig { .. } => {
                "This project is too big for me. Try splitting it into two projects.".into()
            }
            Self::Internal { .. } => {
                "Something inside me went wrong with this block. Press ZONK! to try again.".into()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_error() -> Vec<ZonkError> {
        let detail = || "ERRNO 5".to_owned();
        crate::every![ZonkError:
            Internal { detail: detail() },
            ProjectUnreadable { detail: detail() },
            ProjectTooBig { detail: detail() },
            // A tuple variant, written with its field's number.
            Area {
                0: AreaError(Arc::new(sample("the card said no")))
            },
        ]
    }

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
            ZonkError::Internal {
                detail: "bug".into()
            }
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
            ZonkError::Internal {
                detail: "full".into()
            }
        );
        assert!(format!("{error:?}").contains("SampleFailed"));
    }

    #[test]
    fn each_error_has_a_kind() {
        for (error, kind) in [
            (
                ZonkError::Internal {
                    detail: "bug".into(),
                },
                Kind::PiFailed,
            ),
            (
                ZonkError::ProjectTooBig {
                    detail: "1 MB".into(),
                },
                Kind::Mistake,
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
        let error = ZonkError::ProjectTooBig {
            detail: "over 1 MB".into(),
        };
        assert_eq!(error.to_string(), r#"project_too_big detail="over 1 MB""#);
        assert_eq!(error.code(), "project_too_big");
    }
}
