//! What can go wrong in keeping projects, their checkpoints and their logs.

use std::{fmt, io};

use thiserror::Error;
use zonk_errors::{Kind, Problem};

/// Why the store couldn't do what was asked.
#[derive(Debug, Error)]
pub enum StoreError {
    /// No project has this ID.
    #[error("project_missing")]
    ProjectMissing,
    /// That checkpoint isn't kept any more.
    #[error("checkpoint_missing")]
    CheckpointMissing,
    /// Another project has this name.
    #[error("name_taken name={name:?}")]
    NameTaken {
        /// The name.
        name: String,
    },
    /// A name is empty or too long.
    #[error("bad_name most={most}")]
    BadName {
        /// The most letters a name can have.
        most: usize,
    },
    /// The Pi keeps no more projects than this.
    #[error("too_many_projects most={most}")]
    TooManyProjects {
        /// The most projects.
        most: usize,
    },
    /// A file or folder couldn't be read or kept.
    #[error("storage_failed what={what:?} cause=[{cause}]")]
    StorageFailed {
        /// The file or folder being read or kept.
        what: String,
        /// What the system reported.
        #[source]
        cause: io::Error,
    },
    /// The system gave no random numbers.
    #[error("no_random what={what:?} detail={detail:?}")]
    NoRandom {
        /// What they were for, such as a new project's ID.
        what: String,
        /// What the system reported.
        detail: String,
    },
    /// The SD card is full.
    #[error("storage_full what={what:?} cause=[{cause}]")]
    StorageFull {
        /// What was being kept, such as a file.
        what: String,
        /// What the system reported.
        #[source]
        cause: io::Error,
    },
    /// Someone else changed the project since this page opened it.
    #[error("project_changed")]
    ProjectChanged,
    /// A newer Zonk made the project.
    #[error("project_newer format={format}")]
    ProjectNewer {
        /// The format it is saved in.
        format: u32,
    },
    /// A newer Zonk made a project in the trash, so it can't be brought back without losing parts.
    #[error("trashed_project_newer format={format}")]
    TrashedProjectNewer {
        /// The format it is saved in.
        format: u32,
    },
    /// The project starts with the Pi, but there is no version to start yet.
    #[error("never_run")]
    NeverRun,
    /// The order asked for doesn't name exactly the projects that start with the Pi.
    #[error("starts_changed")]
    StartsChanged,
}

impl StoreError {
    /// The file or folder `what` couldn't be read or kept, because of `cause`. A full card has
    /// its own error. Only for files and folders: anything else that breaks is not the card's
    /// fault, and saying it is sends whoever looks the wrong way.
    #[must_use]
    pub fn failed(what: impl fmt::Display, cause: io::Error) -> Self {
        let what = what.to_string();
        match cause.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => {
                Self::StorageFull { what, cause }
            }
            _ => Self::StorageFailed { what, cause },
        }
    }

    /// The system gave no random numbers for `what`, and said `cause`.
    #[must_use]
    pub fn no_random(what: impl fmt::Display, cause: impl fmt::Display) -> Self {
        Self::NoRandom {
            what: what.to_string(),
            detail: cause.to_string(),
        }
    }
}

/// Two errors are the same when their codes and log text are, whatever caused them. The system's
/// errors can't be compared, so this is how tests compare the store's answers.
impl PartialEq for StoreError {
    fn eq(&self, other: &Self) -> bool {
        self.code() == other.code() && self.to_string() == other.to_string()
    }
}

impl Problem for StoreError {
    fn code(&self) -> &'static str {
        match self {
            Self::ProjectMissing => "project_missing",
            Self::CheckpointMissing => "checkpoint_missing",
            Self::NameTaken { .. } => "name_taken",
            Self::BadName { .. } => "bad_name",
            Self::TooManyProjects { .. } => "too_many_projects",
            Self::StorageFailed { .. } => "storage_failed",
            Self::NoRandom { .. } => "no_random",
            Self::StorageFull { .. } => "storage_full",
            Self::ProjectChanged => "project_changed",
            Self::ProjectNewer { .. } => "project_newer",
            Self::TrashedProjectNewer { .. } => "trashed_project_newer",
            Self::NeverRun => "never_run",
            Self::StartsChanged => "starts_changed",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::ProjectMissing => "I can't find this project. It may have been deleted.".into(),
            Self::CheckpointMissing => {
                "I can't find that checkpoint any more. Pick another one.".into()
            }
            Self::NameTaken { name } => {
                format!("You already have a project called {name}. Try another name.")
            }
            Self::BadName { most } => format!("Give it a name with 1 to {most} letters."),
            Self::TooManyProjects { most } => {
                format!("You have {most} projects, and I can't keep more. Delete one first.")
            }
            Self::StorageFailed { .. } => {
                "I couldn't use the SD card. Keep this page open and tell your teacher.".into()
            }
            Self::NoRandom { .. } => {
                "Something inside me went wrong. Try that again. If it keeps happening, tell your teacher."
                    .into()
            }
            Self::StorageFull { .. } => {
                "The SD card is full. Keep this page open and empty the deleted projects in My projects."
                    .into()
            }
            Self::ProjectChanged => {
                "This project was changed on another page. I kept your blocks as a checkpoint."
                    .into()
            }
            Self::ProjectNewer { .. } => {
                "This project was made with a newer Zonk. You can look, but not change it.".into()
            }
            Self::TrashedProjectNewer { .. } => {
                "This project was made with a newer Zonk, so it can't come out of the trash here. Update Zonk, then try again."
                    .into()
            }
            Self::NeverRun => {
                "Press ZONK! on this project once, so I know which version to start.".into()
            }
            Self::StartsChanged => {
                "The projects that start with the Pi changed on another page. Here they are again."
                    .into()
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::ProjectMissing | Self::CheckpointMissing => Kind::Missing,
            Self::NameTaken { .. } | Self::ProjectChanged | Self::StartsChanged => Kind::Clash,
            Self::StorageFailed { .. } | Self::NoRandom { .. } | Self::StorageFull { .. } => {
                Kind::PiFailed
            }
            Self::BadName { .. }
            | Self::TooManyProjects { .. }
            | Self::ProjectNewer { .. }
            | Self::TrashedProjectNewer { .. }
            | Self::NeverRun => Kind::Mistake,
        }
    }
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<StoreError> {
    let cause = || io::Error::from_raw_os_error(28);
    zonk_errors::every![StoreError:
        ProjectMissing,
        CheckpointMissing,
        NameTaken {
            name: "Motion alarm".into(),
        },
        BadName { most: 40 },
        TooManyProjects { most: 200 },
        StorageFailed {
            what: "projects/1/project.json".into(),
            cause: cause(),
        },
        NoRandom {
            what: "a new project's ID".into(),
            detail: "unexpected situation".into(),
        },
        StorageFull {
            what: "projects/1/project.json".into(),
            cause: cause(),
        },
        ProjectChanged,
        ProjectNewer { format: 2 },
        TrashedProjectNewer { format: 2 },
        NeverRun,
        StartsChanged,
    ]
}

#[cfg(test)]
mod tests {
    use zonk_errors::{ZonkError, testing::check_every};

    use super::*;

    #[test]
    fn every_error_has_its_own_code_and_a_short_plain_message() {
        let errors: Vec<ZonkError> = every_error().into_iter().map(ZonkError::from).collect();
        check_every(&errors, &[]);
    }

    #[test]
    fn each_error_has_a_kind() {
        let kinds: Vec<(&str, Kind)> = every_error()
            .iter()
            .map(|error| (error.code(), error.kind()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("project_missing", Kind::Missing),
                ("checkpoint_missing", Kind::Missing),
                ("name_taken", Kind::Clash),
                ("bad_name", Kind::Mistake),
                ("too_many_projects", Kind::Mistake),
                ("storage_failed", Kind::PiFailed),
                ("no_random", Kind::PiFailed),
                ("storage_full", Kind::PiFailed),
                ("project_changed", Kind::Clash),
                ("project_newer", Kind::Mistake),
                ("trashed_project_newer", Kind::Mistake),
                ("never_run", Kind::Mistake),
                ("starts_changed", Kind::Clash),
            ]
        );
    }

    #[test]
    fn a_failed_write_keeps_its_cause_and_the_log_shows_it() {
        let cause = io::Error::new(io::ErrorKind::PermissionDenied, "the card is read only");
        let error = ZonkError::from(StoreError::failed("projects/1/project.json", cause));
        assert_eq!(
            error.to_string(),
            r#"storage_failed what="projects/1/project.json" cause=[the card is read only]"#
        );
        let source = std::error::Error::source(&error).and_then(|source| {
            source
                .downcast_ref::<io::Error>()
                .map(|cause| (cause.kind(), cause.to_string()))
        });
        assert_eq!(
            source,
            Some((
                io::ErrorKind::PermissionDenied,
                "the card is read only".into()
            ))
        );
    }

    #[test]
    fn errors_are_the_same_when_their_code_and_log_text_are() {
        let failed = |text| StoreError::failed("x", io::Error::other(text));
        assert_eq!(failed("gone"), failed("gone"));
        assert_ne!(failed("gone"), failed("lost"));
        assert_ne!(
            failed("gone"),
            StoreError::failed("x", io::Error::new(io::ErrorKind::StorageFull, "gone"))
        );
        assert_eq!(StoreError::NeverRun, StoreError::NeverRun);
        assert_ne!(StoreError::NeverRun, StoreError::ProjectChanged);
    }

    #[test]
    fn a_full_card_has_its_own_error() {
        for kind in [io::ErrorKind::StorageFull, io::ErrorKind::QuotaExceeded] {
            let error = StoreError::failed("x", kind.into());
            assert!(matches!(error, StoreError::StorageFull { .. }), "{error}");
        }
        let error = StoreError::failed("x", io::ErrorKind::NotFound.into());
        assert!(matches!(error, StoreError::StorageFailed { .. }), "{error}");
    }
}
