//! What can go wrong reading teachers' pathways: a folder that can't be looked in, a pathway
//! that can't be read, something in one that didn't read as meant, and two with the same name.

use thiserror::Error;
use zonk_errors::{Kind, Problem};

use crate::pathway::{Note, PathwayFault};

/// Why a pathway, or the folder of them, couldn't be read as it was meant to be.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PathwayError {
    /// The folder of teachers' pathways is there but can't be looked in.
    #[error("pathways_unreadable folder={folder:?} detail={detail:?}")]
    FolderUnreadable {
        /// The folder.
        folder: String,
        /// What the system reported.
        detail: String,
    },
    /// A teacher's pathway can't be read, so it was left out.
    #[error("pathway_unreadable pathway={pathway:?} reason=[{fault}]")]
    Unreadable {
        /// Its file or folder name.
        pathway: String,
        /// Why not.
        #[source]
        fault: PathwayFault,
    },
    /// Something in a pathway was read, but not as it was meant to be.
    #[error("pathway_note pathway={pathway:?} at=[{note}]")]
    Note {
        /// Its file or folder name.
        pathway: String,
        /// What, and where.
        note: Note,
    },
    /// Two pathways have the same name in lesson addresses, so the second was left out.
    #[error("pathway_same_name pathway={pathway:?} other={other:?}")]
    SameName {
        /// The one left out.
        pathway: String,
        /// The one read first.
        other: String,
    },
}

/// Words that end a message, with a full stop if they haven't one. Their first letter stays as
/// it is, because it may start a file name.
fn ended(text: &str) -> String {
    let ending = if text.ends_with('.') { "" } else { "." };
    format!("{text}{ending}")
}

impl Problem for PathwayError {
    fn code(&self) -> &'static str {
        match self {
            Self::FolderUnreadable { .. } => "pathways_unreadable",
            Self::Unreadable { .. } => "pathway_unreadable",
            Self::Note { .. } => "pathway_note",
            Self::SameName { .. } => "pathway_same_name",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::FolderUnreadable { folder, .. } => {
                format!(
                    "I can't look in {folder} for pathways. Check the SD card, then restart the Pi."
                )
            }
            Self::Unreadable { pathway, fault } => format!(
                "I left out the pathway {pathway}: {}",
                ended(&fault.to_string())
            ),
            Self::Note { pathway, note } => {
                format!("In the pathway {pathway}, {}", ended(&note.to_string()))
            }
            Self::SameName { pathway, other } => format!(
                "I left out the pathway {pathway}, because {other} makes the same lesson addresses. Rename one of them."
            ),
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::FolderUnreadable { .. } => Kind::PiFailed,
            Self::Unreadable { .. } | Self::Note { .. } => Kind::Mistake,
            Self::SameName { .. } => Kind::Clash,
        }
    }
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<PathwayError> {
    zonk_errors::every![PathwayError:
        FolderUnreadable {
            folder: "/boot/firmware/zonk/pathways".into(),
            detail: "Permission denied (os error 13)".into(),
        },
        Unreadable {
            pathway: "Club week".into(),
            fault: PathwayFault::EmptyTab { tab: "1 Day one".into() },
        },
        Note {
            pathway: "Club week".into(),
            note: Note {
                file: "1 Day one/2 Buttons.md".into(),
                line: 12,
                what: "the link [[Loop]] goes to no lesson".into(),
            },
        },
        SameName {
            pathway: "club-week".into(),
            other: "Club week".into(),
        },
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

    /// The codes pages and the log look for, the same as when these errors were the web
    /// server's.
    #[test]
    fn each_error_keeps_its_code() {
        let codes: Vec<&str> = every_error().iter().map(Problem::code).collect();
        assert_eq!(
            codes,
            [
                "pathways_unreadable",
                "pathway_unreadable",
                "pathway_note",
                "pathway_same_name"
            ]
        );
    }

    #[test]
    fn each_error_has_a_kind() {
        for (error, kind) in [
            (
                PathwayError::FolderUnreadable {
                    folder: "pathways".into(),
                    detail: "denied".into(),
                },
                Kind::PiFailed,
            ),
            (
                PathwayError::Unreadable {
                    pathway: "Week".into(),
                    fault: PathwayFault::NoTabs,
                },
                Kind::Mistake,
            ),
            (
                PathwayError::Note {
                    pathway: "Week".into(),
                    note: Note {
                        file: "a.md".into(),
                        line: 1,
                        what: "x".into(),
                    },
                },
                Kind::Mistake,
            ),
            (
                PathwayError::SameName {
                    pathway: "week".into(),
                    other: "Week".into(),
                },
                Kind::Clash,
            ),
        ] {
            assert_eq!(error.kind(), kind, "{error}");
        }
    }

    #[test]
    fn a_pathway_problem_names_the_pathway_and_keeps_the_teacher_s_file_names() {
        let unreadable = |fault| PathwayError::Unreadable {
            pathway: "Club week".into(),
            fault,
        };
        let note = |what: &str| PathwayError::Note {
            pathway: "Club week".into(),
            note: Note {
                file: "day one/buttons.md".into(),
                line: 12,
                what: what.into(),
            },
        };
        for (error, message) in [
            (
                unreadable(PathwayFault::EmptyTab {
                    tab: "day one".into(),
                }),
                "I left out the pathway Club week: the tab day one has no lessons.",
            ),
            (
                unreadable(PathwayFault::Properties {
                    file: "day one/buttons.md".into(),
                    line: 2,
                    what: "a property is written as name: value".into(),
                }),
                "I left out the pathway Club week: day one/buttons.md, line 2: a property is written as name: value.",
            ),
            (
                note("the link [[Loop]] goes to no lesson"),
                "In the pathway Club week, day one/buttons.md, line 12: the link [[Loop]] goes to no lesson.",
            ),
            (
                note("it ends."),
                "In the pathway Club week, day one/buttons.md, line 12: it ends.",
            ),
        ] {
            assert_eq!(error.message(), message);
        }
        assert_eq!(
            unreadable(PathwayFault::NoTabs).to_string(),
            "pathway_unreadable pathway=\"Club week\" reason=[there are no tabs: put each tab's lessons in a folder at the top of the pathway]"
        );
        assert_eq!(
            note("x").to_string(),
            "pathway_note pathway=\"Club week\" at=[day one/buttons.md, line 12: x]"
        );
    }
}
