//! The messages of the live connection, as JSON. Each says what kind it is, so a new kind can be
//! added and whoever doesn't know it leaves it alone.

use serde::{Deserialize, Serialize};

use crate::{Live, Running, api::Editor};

/// The version of these messages. It goes up when one changes in a way that an older page
/// would get wrong, and such a page then asks to be loaded again.
pub const LIVE_VERSION: u32 = 1;

/// What the Pi sends to a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FromPi {
    /// What the page should show now.
    Seen(Seen),
}

/// What a page sends to the Pi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FromPage {
    /// The project it has open. Saying it again shows that the page is still there.
    Watching {
        /// The project's ID, or nothing when no project is open.
        project: Option<String>,
    },
    /// A kind this Zonk doesn't know, from a newer page. It is left alone.
    #[serde(other)]
    Unknown,
}

/// What a page sees, up to 10 times a second.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    /// [`LIVE_VERSION`], in the first message of a connection only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// Every project that is running.
    pub running: Vec<Running>,
    /// The project that the page said it has open. With no `project`, it has been deleted.
    pub asked: Option<String>,
    /// The project the page has open.
    pub project: Option<SeenProject>,
}

/// The project a page has open, as it is now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeenProject {
    /// Its ID.
    pub id: String,
    /// Goes up each time its blocks are saved.
    pub revision: u64,
    /// Its name.
    pub name: String,
    /// Whether it runs when the Pi turns on.
    pub start_with_pi: bool,
    /// Whether this page may change it.
    pub editor: Editor,
    /// The revision it had when it was last run.
    pub ran_revision: Option<u64>,
    /// Its run, or its last one.
    pub live: Option<Live>,
    /// How many lines its log has had, so a page showing the log knows to look again.
    pub log_lines: u64,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn seen() -> Seen {
        Seen {
            version: None,
            running: Vec::new(),
            asked: Some("a".into()),
            project: Some(SeenProject {
                id: "a".into(),
                revision: 3,
                name: "Lights".into(),
                start_with_pi: true,
                editor: Editor::You,
                ran_revision: Some(2),
                live: None,
                log_lines: 7,
            }),
        }
    }

    #[test]
    fn what_a_page_sees_says_its_kind_and_its_version_only_when_it_has_one() {
        let json = json!({
            "kind": "seen", "running": [], "asked": "a",
            "project": {
                "id": "a", "revision": 3, "name": "Lights", "start_with_pi": true,
                "editor": "you", "ran_revision": 2, "live": null, "log_lines": 7,
            },
        });
        let message = FromPi::Seen(seen());
        assert_eq!(serde_json::to_value(&message).unwrap(), json);
        assert_eq!(serde_json::from_value::<FromPi>(json).unwrap(), message);

        let first = FromPi::Seen(Seen {
            version: Some(LIVE_VERSION),
            project: None,
            asked: None,
            ..seen()
        });
        let json = json!({
            "kind": "seen", "version": 1, "running": [], "asked": null, "project": null,
        });
        assert_eq!(serde_json::to_value(&first).unwrap(), json);
        assert_eq!(serde_json::from_value::<FromPi>(json).unwrap(), first);
    }

    #[test]
    fn a_page_says_which_project_it_watches() {
        let watching = FromPage::Watching {
            project: Some("a".into()),
        };
        let json = json!({ "kind": "watching", "project": "a" });
        assert_eq!(serde_json::to_value(&watching).unwrap(), json);
        assert_eq!(serde_json::from_value::<FromPage>(json).unwrap(), watching);
        let none = json!({ "kind": "watching", "project": null });
        assert_eq!(
            serde_json::from_value::<FromPage>(none).unwrap(),
            FromPage::Watching { project: None }
        );
    }

    #[test]
    fn a_kind_from_a_newer_page_is_read_as_unknown_and_no_kind_is_refused() {
        let newer = json!({ "kind": "wave", "at": "everyone" });
        assert_eq!(
            serde_json::from_value::<FromPage>(newer).unwrap(),
            FromPage::Unknown
        );
        assert!(serde_json::from_value::<FromPage>(json!({ "project": "a" })).is_err());
        assert!(serde_json::from_value::<FromPi>(json!({ "kind": "wave" })).is_err());
    }
}
