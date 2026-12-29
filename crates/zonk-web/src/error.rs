//! What can go wrong in the web server: logging in, one page at a time and starting with the Pi.

use thiserror::Error;
use zonk_errors::{Kind, Problem};

use crate::pathways::{Note, PathwayFault};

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
    /// The folder of teachers' pathways is there but can't be looked in.
    #[error("pathways_unreadable folder={folder:?} detail={detail:?}")]
    PathwaysUnreadable {
        /// The folder.
        folder: String,
        /// What the system reported.
        detail: String,
    },
    /// A teacher's pathway can't be read, so it was left out.
    #[error("pathway_unreadable pathway={pathway:?} reason=[{fault}]")]
    PathwayUnreadable {
        /// Its file or folder name.
        pathway: String,
        /// Why not.
        #[source]
        fault: PathwayFault,
    },
    /// Something in a pathway was read, but not as it was meant to be.
    #[error("pathway_note pathway={pathway:?} at=[{note}]")]
    PathwayNote {
        /// Its file or folder name.
        pathway: String,
        /// What, and where.
        note: Note,
    },
    /// Two pathways have the same name in lesson addresses, so the second was left out.
    #[error("pathway_same_name pathway={pathway:?} other={other:?}")]
    PathwaySameName {
        /// The one left out.
        pathway: String,
        /// The one read first.
        other: String,
    },
    /// A page asked for a picture that a pathway hasn't got.
    #[error("no_picture pathway={pathway:?} picture={picture:?}")]
    NoPicture {
        /// The pathway's ID.
        pathway: String,
        /// The picture's path.
        picture: String,
    },
    /// A page asked for a starter project that a pathway hasn't got.
    #[error("no_starter pathway={pathway:?} project={project:?}")]
    NoStarter {
        /// The pathway's ID.
        pathway: String,
        /// The project's path.
        project: String,
    },
    /// A page asked for a pathway that this Pi hasn't got.
    #[error("no_pathway id={id:?}")]
    NoPathway {
        /// What it asked for.
        id: String,
    },
    /// The code answering a request crashed, because of a mistake in Zonk.
    #[error("request_broke detail={detail:?}")]
    RequestBroke {
        /// What the system reported.
        detail: String,
    },
}

/// Words that end a message, with a full stop if they haven't one. Their first letter stays as
/// it is, because it may start a file name.
fn ended(text: &str) -> String {
    let ending = if text.ends_with('.') { "" } else { "." };
    format!("{text}{ending}")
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
            Self::PathwaysUnreadable { .. } => "pathways_unreadable",
            Self::PathwayUnreadable { .. } => "pathway_unreadable",
            Self::PathwayNote { .. } => "pathway_note",
            Self::PathwaySameName { .. } => "pathway_same_name",
            Self::NoPathway { .. } => "no_pathway",
            Self::NoPicture { .. } => "no_picture",
            Self::NoStarter { .. } => "no_starter",
            Self::RequestBroke { .. } => "request_broke",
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
            Self::PathwaysUnreadable { folder, .. } => {
                format!(
                    "I can't look in {folder} for pathways. Check the SD card, then restart the Pi."
                )
            }
            Self::PathwayUnreadable { pathway, fault } => format!(
                "I left out the pathway {pathway}: {}",
                ended(&fault.to_string())
            ),
            Self::PathwayNote { pathway, note } => {
                format!("In the pathway {pathway}, {}", ended(&note.to_string()))
            }
            Self::PathwaySameName { pathway, other } => format!(
                "I left out the pathway {pathway}, because {other} makes the same lesson addresses. Rename one of them."
            ),
            Self::NoPicture { pathway, picture } => {
                format!("The pathway {pathway} has no picture called {picture}. Refresh the page.")
            }
            Self::NoStarter { pathway, project } => format!(
                "The pathway {pathway} has no starter project called {project}. Refresh the page."
            ),
            Self::NoPathway { id } => {
                format!(
                    "This Pi has no pathway called {id}. Refresh the page to see the ones it has."
                )
            }
            Self::RequestBroke { .. } => {
                "Something inside me went wrong. Try that again. If it keeps happening, tell your teacher."
                    .into()
            }
        }
    }

    fn kind(&self) -> Kind {
        match self {
            Self::NotLoggedIn | Self::WrongCode => Kind::LoginNeeded,
            Self::ClassCodeUnknown => Kind::Locked,
            Self::TooManyGuesses { .. } => Kind::TooManyTries,
            Self::WebUnavailable { .. }
            | Self::PathwaysUnreadable { .. }
            | Self::RequestBroke { .. } => Kind::PiFailed,
            Self::BadRequest { .. } | Self::PathwayUnreadable { .. } | Self::PathwayNote { .. } => {
                Kind::Mistake
            }
            Self::PathwaySameName { .. } => Kind::Clash,
            Self::NoPathway { .. } | Self::NoPicture { .. } | Self::NoStarter { .. } => {
                Kind::Missing
            }
        }
    }
}

/// Every error of this area, one of each, for the tests that check them all.
#[cfg(any(test, feature = "test-fixtures"))]
#[must_use]
pub fn every_error() -> Vec<WebError> {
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
        PathwaysUnreadable {
            folder: "/boot/firmware/zonk/pathways".into(),
            detail: "Permission denied (os error 13)".into(),
        },
        PathwayUnreadable {
            pathway: "Club week".into(),
            fault: PathwayFault::EmptyTab { tab: "1 Day one".into() },
        },
        PathwayNote {
            pathway: "Club week".into(),
            note: Note {
                file: "1 Day one/2 Buttons.md".into(),
                line: 12,
                what: "the link [[Loop]] goes to no lesson".into(),
            },
        },
        PathwaySameName {
            pathway: "club-week".into(),
            other: "Club week".into(),
        },
        NoPathway {
            id: "Club week".into(),
        },
        NoPicture {
            pathway: "Club week".into(),
            picture: "doorbell.png".into(),
        },
        NoStarter {
            pathway: "Club week".into(),
            project: "Doorbell.json".into(),
        },
        RequestBroke {
            detail: "task 12 panicked with message \"oops\"".into(),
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

    #[test]
    fn each_error_has_a_kind() {
        for (error, kind) in [
            (WebError::NotLoggedIn, Kind::LoginNeeded),
            (WebError::WrongCode, Kind::LoginNeeded),
            (WebError::ClassCodeUnknown, Kind::Locked),
            (WebError::TooManyGuesses { seconds: 30 }, Kind::TooManyTries),
            (
                WebError::WebUnavailable {
                    port: 80,
                    detail: "taken".into(),
                },
                Kind::PiFailed,
            ),
            (
                WebError::PathwaysUnreadable {
                    folder: "pathways".into(),
                    detail: "denied".into(),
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
                WebError::PathwayUnreadable {
                    pathway: "Week".into(),
                    fault: PathwayFault::NoTabs,
                },
                Kind::Mistake,
            ),
            (
                WebError::PathwayNote {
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
                WebError::PathwaySameName {
                    pathway: "week".into(),
                    other: "Week".into(),
                },
                Kind::Clash,
            ),
            (WebError::NoPathway { id: "Week".into() }, Kind::Missing),
            (
                WebError::NoPicture {
                    pathway: "Week".into(),
                    picture: "a.png".into(),
                },
                Kind::Missing,
            ),
            (
                WebError::NoStarter {
                    pathway: "Week".into(),
                    project: "a.json".into(),
                },
                Kind::Missing,
            ),
            (
                WebError::RequestBroke {
                    detail: "panicked".into(),
                },
                Kind::PiFailed,
            ),
        ] {
            assert_eq!(error.kind(), kind, "{error}");
        }
    }

    #[test]
    fn a_pathway_problem_names_the_pathway_and_keeps_the_teacher_s_file_names() {
        let unreadable = |fault| WebError::PathwayUnreadable {
            pathway: "Club week".into(),
            fault,
        };
        let note = |what: &str| WebError::PathwayNote {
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
