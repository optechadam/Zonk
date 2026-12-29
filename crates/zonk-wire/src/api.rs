//! What the HTTP API takes and sends, as JSON. A program that talks to a Pi uses these types
//! instead of copying their fields.
//!
//! A project's blocks are Blockly's saved JSON, which this crate doesn't read. A type that
//! carries them takes them as `W`, whatever the program keeps them in.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::RunId;

/// The name a page gives itself when it loads, so the Pi can tell one page from another. It is
/// 1 to 64 letters, digits, `-` and `_`, checked when it is made, so it is safe to write in a
/// log or use as part of another name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PageId(String);

impl PageId {
    /// The longest name a page can have.
    pub const LONGEST: usize = 64;

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why something isn't the name of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAPage {
    /// It has no letters at all.
    Empty,
    /// It is longer than [`PageId::LONGEST`].
    TooLong,
    /// It has something other than letters, digits, `-` and `_`.
    OddLetter,
}

impl std::fmt::Display for NotAPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Empty => "a page's name can't be empty",
            Self::TooLong => "a page's name is 64 letters at most",
            Self::OddLetter => "a page's name has only letters, digits, - and _",
        })
    }
}

impl std::error::Error for NotAPage {}

impl TryFrom<String> for PageId {
    type Error = NotAPage;

    fn try_from(name: String) -> Result<Self, NotAPage> {
        if name.is_empty() {
            Err(NotAPage::Empty)
        } else if name.len() > Self::LONGEST {
            Err(NotAPage::TooLong)
        } else if name
            .bytes()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == b'-' || letter == b'_')
        {
            Ok(Self(name))
        } else {
            Err(NotAPage::OddLetter)
        }
    }
}

impl std::str::FromStr for PageId {
    type Err = NotAPage;

    fn from_str(name: &str) -> Result<Self, NotAPage> {
        Self::try_from(name.to_owned())
    }
}

impl From<PageId> for String {
    fn from(page: PageId) -> Self {
        page.0
    }
}

impl std::fmt::Display for PageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Asks to be let in, at `/api/login`. Printing one leaves the code out, so a log line can't
/// show it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Login {
    /// The class code that was typed.
    pub code: String,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Login { code: hidden }")
    }
}

/// Asks for a new project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProject<W> {
    /// Its name.
    pub name: String,
    /// Its blocks. Without them it starts empty.
    pub workspace: Option<W>,
}

/// Says which page is asking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// The name the page gave itself when it loaded.
    pub page: PageId,
    /// When opening a project: take it from the page that is changing it.
    #[serde(default)]
    pub take_over: bool,
}

/// Saves a project's blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Save<W> {
    /// The page that is saving.
    pub page: PageId,
    /// The revision the page last saw. A save over a newer one is refused.
    pub revision: u64,
    /// The blocks.
    pub workspace: W,
}

/// Gives a project a new name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Name {
    /// The page that is asking.
    pub page: PageId,
    /// The new name.
    pub name: String,
}

/// Asks for a copy of a project. Any page can ask, whoever is changing the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Duplicate {
    /// The copy's name.
    pub name: String,
}

/// Turns "Run when the Pi turns on" on or off. Only a page that may change the project can.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switch {
    /// The page that is asking.
    pub page: PageId,
    /// Whether the project starts with the Pi.
    pub on: bool,
}

/// The order that projects start in when the Pi turns on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    /// The ID of every project that starts with the Pi, first to last.
    pub ids: Vec<String>,
}

/// How to start a project: with ZONK!, or paused before its first block, where to pause, and in
/// slow motion.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HowToRun {
    /// Pause before the first block.
    pub step: bool,
    /// The ID of each block to pause at.
    pub breakpoints: BTreeSet<String>,
    /// Slow motion: the seconds before each block, or nothing for full speed.
    pub slow: Option<f64>,
}

/// Changes where a run pauses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Breakpoints {
    /// The ID of each block to pause at.
    pub blocks: BTreeSet<String>,
}

/// Changes how slowly a run goes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slow {
    /// The seconds before each block, or nothing for full speed.
    pub seconds: Option<f64>,
}

/// An answer typed in the console, for the oldest question a run's "ask" printed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typed {
    /// What was typed.
    pub text: String,
}

/// Asks for a checkpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewCheckpoint {
    /// Its name. Without one, or with a blank one, it is called "Saved by you".
    pub name: Option<String>,
}

/// How a project's log is wanted, in the address of the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogForm {
    /// A text file to keep, instead of data for a page.
    #[serde(default)]
    pub file: bool,
}

/// Plays a tune that someone is writing, to hear it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TryTune {
    /// The page that is asking.
    pub page: PageId,
    /// The type of block that plays tunes on this kind of buzzer.
    pub block: String,
    /// The socket the buzzer is in.
    pub socket: String,
    /// The notes, as the tune grid writes them.
    pub notes: String,
    /// Beats in a minute.
    pub tempo: f64,
}

/// The reply to a request that worked and has nothing more to say: `{}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Done {}

/// Who the editor is, and whether this browser may use it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// The Pi's name on the network.
    pub name: String,
    /// Whether nobody may use the editor, because its settings couldn't be read.
    pub locked: bool,
    /// Whether this browser has been let in.
    pub logged_in: bool,
}

/// What the status page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// The Pi's name on the network.
    pub name: String,
    /// The version of Zonk.
    pub version: String,
    /// Where its source code is.
    pub source: String,
    /// Its license.
    pub license: String,
    /// Whether other computers can reach the editor.
    pub on_network: bool,
    /// Whether the editor asks for a class code.
    pub class_code: bool,
    /// What went wrong while Zonk started.
    pub problems: Vec<Trouble>,
}

/// A problem on the status page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trouble {
    /// In a kid's words.
    pub message: String,
    /// For whoever fixes it.
    pub detail: String,
}

/// Who may change a project, as one page sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Editor {
    /// This page.
    You,
    /// Another page, which is still there.
    SomeoneElse,
    /// No page.
    Nobody,
}

/// A project that was opened. `P` is the project without its blocks, as the list of projects
/// gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opened<P, W> {
    /// The project without its blocks.
    pub project: P,
    /// Whether the page that opened it may change it.
    pub editor: Editor,
    /// Its blocks.
    pub workspace: W,
}

/// A project's revision after it was saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    /// The new revision, to send with the next save.
    pub revision: u64,
}

/// What may keep projects from starting with the Pi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Warned {
    /// The warning in a kid's words, if there is one.
    pub warning: Option<String>,
    /// Whether it is about two projects wanting the same socket.
    pub clash: bool,
}

/// A project in the list of those that start with the Pi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartNow {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What would keep it from starting, in a kid's words.
    pub problem: Option<String>,
}

/// A run that started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Started {
    /// The run, to name it in later requests.
    pub run: RunId,
    /// What may keep the project from starting with the Pi, in a kid's words.
    pub warning: Option<String>,
    /// Whether the warning is about two projects wanting the same socket.
    pub clash: bool,
}

/// A checkpoint that was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    /// Its number.
    pub number: u64,
}

/// The run that plays a tune being tried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trying {
    /// The run, to stop it by.
    pub run: RunId,
}

/// Why the Pi said no to a request, as every refusal's body has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    /// The error's short name, which pages and tests check.
    pub code: String,
    /// The words for the student.
    pub message: String,
    /// Blockly's ID for the block the problem is on, if one is to blame. Sent as `null` when
    /// there is none.
    #[serde(default)]
    pub block: Option<String>,
    /// The run that has what was asked for, when something else got there first. Sent as `null`
    /// when there is none.
    #[serde(default)]
    pub holder: Option<RunId>,
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use serde::de::DeserializeOwned;
    use serde_json::{Value as Json, json};

    use super::*;

    /// Checks that a value is written as exactly this JSON, and read back from it.
    fn pin<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T, json: Json) {
        assert_eq!(serde_json::to_value(value).unwrap(), json);
        assert_eq!(&serde_json::from_value::<T>(json).unwrap(), value);
    }

    fn refused<T: DeserializeOwned + Debug>(json: Json) {
        let read = serde_json::from_value::<T>(json.clone());
        assert!(read.is_err(), "{json} was read as {read:?}");
    }

    fn set(blocks: &[&str]) -> BTreeSet<String> {
        blocks.iter().map(|block| (*block).to_owned()).collect()
    }

    #[test]
    fn a_pages_name_is_short_and_has_only_plain_letters() {
        let longest = "a".repeat(PageId::LONGEST);
        for name in ["a", "p1", "4011-22-3-4", "Tab_2", longest.as_str()] {
            let page: PageId = name.parse().unwrap();
            assert_eq!((page.as_str(), page.to_string().as_str()), (name, name));
            pin(&page, json!(name));
        }
        let too_long = "a".repeat(PageId::LONGEST + 1);
        for (name, why) in [
            ("", NotAPage::Empty),
            (too_long.as_str(), NotAPage::TooLong),
            ("two words", NotAPage::OddLetter),
            ("a/b", NotAPage::OddLetter),
            ("line\nbreak", NotAPage::OddLetter),
            ("é", NotAPage::OddLetter),
        ] {
            assert_eq!(name.parse::<PageId>(), Err(why), "{name:?}");
            assert!(!why.to_string().is_empty());
            refused::<PageId>(json!(name));
            refused::<Page>(json!({ "page": name }));
        }
        refused::<PageId>(json!(7));
    }

    #[test]
    fn a_refusal_names_its_block_and_holder_or_sends_null() {
        let plain = Refusal {
            code: "project_missing".into(),
            message: "I can't find that project.".into(),
            block: None,
            holder: None,
        };
        pin(
            &plain,
            json!({
                "code": "project_missing",
                "message": "I can't find that project.",
                "block": null,
                "holder": null,
            }),
        );
        let clash = Refusal {
            code: "socket_busy".into(),
            message: "D5 is busy.".into(),
            block: Some("b7".into()),
            holder: Some(RunId::new(3)),
        };
        pin(
            &clash,
            json!({
                "code": "socket_busy",
                "message": "D5 is busy.",
                "block": "b7",
                "holder": 3,
            }),
        );
        let without = json!({ "code": "project_missing", "message": "I can't find that project." });
        assert_eq!(serde_json::from_value::<Refusal>(without).unwrap(), plain);
        refused::<Refusal>(json!({ "message": "No code." }));
    }

    #[test]
    fn logging_in_sends_the_code() {
        let login = Login {
            code: "1234".into(),
        };
        pin(&login, json!({ "code": "1234" }));
    }

    #[test]
    fn a_login_never_prints_the_code() {
        let login = Login {
            code: "Blue Rocket".into(),
        };
        let printed = format!("{login:?} {login:#?}");
        assert!(
            !printed.contains("Blue") && !printed.contains("Rocket"),
            "{printed}"
        );
        assert!(printed.contains("Login"), "{printed}");
    }

    #[test]
    fn a_new_project_has_a_name_and_may_have_blocks() {
        let with = NewProject {
            name: "Lights".into(),
            workspace: Some(json!({ "blocks": {} })),
        };
        pin(
            &with,
            json!({ "name": "Lights", "workspace": { "blocks": {} } }),
        );
        let without: NewProject<Json> =
            serde_json::from_value(json!({ "name": "Lights" })).unwrap();
        assert_eq!(without.workspace, None);
        refused::<NewProject<Json>>(json!({ "workspace": {} }));
    }

    #[test]
    fn a_page_names_itself_and_takes_over_only_when_it_says_so() {
        let page = Page {
            page: "p1".parse().unwrap(),
            take_over: true,
        };
        pin(&page, json!({ "page": "p1", "take_over": true }));
        let plain: Page = serde_json::from_value(json!({ "page": "p1" })).unwrap();
        assert!(!plain.take_over);
        refused::<Page>(json!({ "take_over": true }));
    }

    #[test]
    fn a_save_has_the_page_the_revision_and_the_blocks() {
        let save = Save {
            page: "p1".parse().unwrap(),
            revision: 4,
            workspace: json!({ "blocks": {} }),
        };
        pin(
            &save,
            json!({ "page": "p1", "revision": 4, "workspace": { "blocks": {} } }),
        );
        refused::<Save<Json>>(json!({ "page": "p1", "revision": 4 }));
    }

    #[test]
    fn a_new_name_comes_with_the_page_that_asks() {
        let name = Name {
            page: "p1".parse().unwrap(),
            name: "Lamps".into(),
        };
        pin(&name, json!({ "page": "p1", "name": "Lamps" }));
    }

    #[test]
    fn a_copy_is_asked_for_by_its_name() {
        let copy = Duplicate {
            name: "Lamps copy".into(),
        };
        pin(&copy, json!({ "name": "Lamps copy" }));
    }

    #[test]
    fn the_start_switch_and_the_start_order() {
        let switch = Switch {
            page: "p1".parse().unwrap(),
            on: true,
        };
        pin(&switch, json!({ "page": "p1", "on": true }));
        // Only a page that may change the project can flip it, so a switch names its page.
        refused::<Switch>(json!({ "on": true }));
        let order = Order {
            ids: vec!["a".into(), "b".into()],
        };
        pin(&order, json!({ "ids": ["a", "b"] }));
    }

    #[test]
    fn how_to_run_says_nothing_for_a_plain_run_and_refuses_what_it_does_not_know() {
        let plain: HowToRun = serde_json::from_value(json!({})).unwrap();
        assert_eq!(plain, HowToRun::default());
        let how = HowToRun {
            step: true,
            breakpoints: set(&["a", "b"]),
            slow: Some(0.5),
        };
        pin(
            &how,
            json!({ "step": true, "breakpoints": ["a", "b"], "slow": 0.5 }),
        );
        refused::<HowToRun>(json!({ "steps": true }));
    }

    #[test]
    fn what_a_run_is_told_refuses_what_it_does_not_know() {
        let breakpoints = Breakpoints {
            blocks: set(&["a"]),
        };
        pin(&breakpoints, json!({ "blocks": ["a"] }));
        refused::<Breakpoints>(json!({ "blocks": [], "more": 1 }));

        pin(&Slow { seconds: Some(2.0) }, json!({ "seconds": 2.0 }));
        pin(&Slow { seconds: None }, json!({ "seconds": null }));
        refused::<Slow>(json!({ "seconds": 1, "more": 1 }));

        pin(&Typed { text: "7".into() }, json!({ "text": "7" }));
        refused::<Typed>(json!({ "text": "7", "more": 1 }));
    }

    #[test]
    fn a_checkpoint_may_be_asked_for_without_a_name() {
        let named = NewCheckpoint {
            name: Some("Mine".into()),
        };
        pin(&named, json!({ "name": "Mine" }));
        let plain: NewCheckpoint = serde_json::from_value(json!({})).unwrap();
        assert_eq!(plain.name, None);
    }

    #[test]
    fn a_log_is_data_for_a_page_unless_a_file_is_asked_for() {
        pin(&LogForm { file: true }, json!({ "file": true }));
        let plain: LogForm = serde_json::from_value(json!({})).unwrap();
        assert!(!plain.file);
    }

    #[test]
    fn trying_a_tune_names_the_block_the_socket_the_notes_and_the_tempo() {
        let tune = TryTune {
            page: "p1".parse().unwrap(),
            block: "mod:buzzer:tune".into(),
            socket: "D5".into(),
            notes: "C4:1".into(),
            tempo: 120.0,
        };
        pin(
            &tune,
            json!({
                "page": "p1", "block": "mod:buzzer:tune", "socket": "D5", "notes": "C4:1",
                "tempo": 120.0,
            }),
        );
    }

    #[test]
    fn done_is_an_empty_object() {
        pin(&Done {}, json!({}));
    }

    #[test]
    fn hello_and_the_status_page() {
        let hello = Hello {
            name: "zonk-07".into(),
            locked: false,
            logged_in: true,
        };
        pin(
            &hello,
            json!({ "name": "zonk-07", "locked": false, "logged_in": true }),
        );
        let status = Status {
            name: "zonk-07".into(),
            version: "1.0.0".into(),
            source: "https://example.org/zonk".into(),
            license: "AGPL-3.0-or-later".into(),
            on_network: true,
            class_code: false,
            problems: vec![Trouble {
                message: "I can't find the board.".into(),
                detail: "no_board".into(),
            }],
        };
        pin(
            &status,
            json!({
                "name": "zonk-07", "version": "1.0.0", "source": "https://example.org/zonk",
                "license": "AGPL-3.0-or-later", "on_network": true, "class_code": false,
                "problems": [{ "message": "I can't find the board.", "detail": "no_board" }],
            }),
        );
    }

    #[test]
    fn an_opened_project_says_who_may_change_it() {
        for (editor, word) in [
            (Editor::You, "you"),
            (Editor::SomeoneElse, "someone_else"),
            (Editor::Nobody, "nobody"),
        ] {
            let opened = Opened {
                project: json!({ "id": "a" }),
                editor,
                workspace: json!({ "blocks": {} }),
            };
            pin(
                &opened,
                json!({ "project": { "id": "a" }, "editor": word, "workspace": { "blocks": {} } }),
            );
        }
    }

    #[test]
    fn what_saving_and_the_start_switch_answer() {
        pin(&Saved { revision: 5 }, json!({ "revision": 5 }));
        let warned = Warned {
            warning: Some("Lights uses D5 too.".into()),
            clash: true,
        };
        pin(
            &warned,
            json!({ "warning": "Lights uses D5 too.", "clash": true }),
        );
        let quiet = Warned {
            warning: None,
            clash: false,
        };
        pin(&quiet, json!({ "warning": null, "clash": false }));
        let start = StartNow {
            id: "a".into(),
            name: "Lights".into(),
            problem: None,
        };
        pin(
            &start,
            json!({ "id": "a", "name": "Lights", "problem": null }),
        );
    }

    #[test]
    fn what_starting_a_run_a_checkpoint_and_a_tune_answer() {
        let started = Started {
            run: RunId::new(3),
            warning: None,
            clash: false,
        };
        pin(
            &started,
            json!({ "run": 3, "warning": null, "clash": false }),
        );
        pin(&Made { number: 9 }, json!({ "number": 9 }));
        let trying = Trying { run: RunId::new(4) };
        pin(&trying, json!({ "run": 4 }));
    }
}
