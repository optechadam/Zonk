//! Reads checks. A check is a folder with a project as the editor saves it, `project.json`, and
//! a `check.toml` beside it that says what should happen when the project runs. `project.json`
//! is the file that **Save to a file** in the editor gives, or only the blocks in it.

use std::{collections::BTreeMap, fs, path::Path, time::Duration};

use serde::Deserialize;
use serde_json::value::RawValue;

use crate::PiTestError;

/// The file that says what a check wants.
pub const CHECK_FILE: &str = "check.toml";
/// The file with the check's project, as the editor saves it.
pub const PROJECT_FILE: &str = "project.json";
/// The longest a check may run, in seconds.
pub const LONGEST_SECONDS: f64 = 3_600.0;
/// The longest name a check can have, so the name of its project fits on the Pi.
pub const LONGEST_NAME: usize = 30;

/// A check, ready to run.
#[derive(Debug, Clone)]
pub struct Check {
    /// The folder it was read from.
    pub folder: String,
    /// Its name.
    pub name: String,
    /// How long it may run before it is stopped.
    pub limit: Duration,
    /// What must be plugged in, and where.
    pub parts: Vec<Part>,
    /// What a person does and is asked. Without it, the check needs no person.
    pub person: Option<Person>,
    /// What the live view must show.
    pub expect: Expect,
    /// The project's blocks, as the editor saved them: Blockly's JSON.
    pub workspace: Box<RawValue>,
}

/// A part and the socket it goes in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The part, as its module names it, such as "LED".
    pub part: String,
    /// The name printed on the board, such as "D16".
    pub socket: String,
}

/// What a check asks of a person.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// What to do or watch for while the project runs, shown before it starts.
    #[serde(rename = "do")]
    pub to_do: Option<String>,
    /// What to ask afterwards, such as "Did the light blink three times?".
    pub question: String,
}

/// What the live view must show for a check to pass. A problem that isn't wanted here never
/// passes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Expect {
    /// Whether the project's stacks must come to their end by themselves before the time limit.
    /// When false, the project is stopped as soon as everything else here has been seen.
    pub ends: bool,
    /// Every line the project prints in the console, in order. Without it, any lines will do.
    pub printed: Option<Vec<String>>,
    /// What each of these variables must hold when it was last seen while the project ran.
    pub variables: BTreeMap<String, Wanted>,
    /// The whole message Zonk must show for a problem, such as "I can't divide by zero. Check
    /// the number after the ÷."
    pub problem: Option<String>,
}

impl Default for Expect {
    fn default() -> Self {
        Self {
            ends: true,
            printed: None,
            variables: BTreeMap::new(),
            problem: None,
        }
    }
}

/// What a variable must hold.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Wanted {
    /// True or false.
    Boolean(bool),
    /// A number.
    Number(f64),
    /// A string.
    String(String),
    /// A list of booleans.
    Booleans(Vec<bool>),
    /// A list of numbers.
    Numbers(Vec<f64>),
    /// A list of strings.
    Strings(Vec<String>),
}

/// `check.toml`, as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckFile {
    name: String,
    seconds: Option<f64>,
    #[serde(default)]
    parts: Vec<Part>,
    person: Option<Person>,
    #[serde(default)]
    expect: Expect,
}

/// `project.json` as **Save to a file** in the editor writes it: the project's name, which a
/// check doesn't use, and its blocks. A file with only the blocks has no `workspace`.
#[derive(Deserialize)]
struct ProjectFile {
    workspace: Option<Box<RawValue>>,
}

/// How long a check runs when it doesn't say.
const USUAL_SECONDS: f64 = 10.0;

/// Reads the check in `folder`.
///
/// # Errors
///
/// [`PiTestError::CheckUnreadable`] if `check.toml` is missing or has a mistake, and
/// [`PiTestError::ProjectUnreadable`] if `project.json` is missing or isn't one JSON object
/// with the project's blocks.
pub fn read_check(folder: &Path) -> Result<Check, PiTestError> {
    let shown = folder.display().to_string();
    let unreadable = |detail: String| PiTestError::CheckUnreadable {
        check: shown.clone(),
        detail,
    };
    let text = fs::read_to_string(folder.join(CHECK_FILE))
        .map_err(|error| unreadable(error.to_string()))?;
    let file: CheckFile = toml::from_str(&text).map_err(|error| unreadable(error.to_string()))?;
    let name = file.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err(unreadable(format!(
            "name must have 1 to {LONGEST_NAME} letters"
        )));
    }
    let seconds = file.seconds.unwrap_or(USUAL_SECONDS);
    let limit = Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|limit| !limit.is_zero() && seconds <= LONGEST_SECONDS)
        .ok_or_else(|| {
            unreadable(format!(
                "seconds must be more than 0 and at most {LONGEST_SECONDS}"
            ))
        })?;
    if file
        .parts
        .iter()
        .any(|part| part.part.trim().is_empty() || part.socket.trim().is_empty())
    {
        return Err(unreadable("a part needs a part and a socket".into()));
    }
    if let Some(person) = &file.person
        && person.question.trim().is_empty()
    {
        return Err(unreadable("person needs a question".into()));
    }
    let no_project = |detail: String| PiTestError::ProjectUnreadable {
        check: shown.clone(),
        detail,
    };
    let project = fs::read_to_string(folder.join(PROJECT_FILE))
        .map_err(|error| no_project(error.to_string()))?;
    let whole: Box<RawValue> =
        serde_json::from_str(&project).map_err(|error| no_project(error.to_string()))?;
    let saved: Result<ProjectFile, _> = serde_json::from_str(whole.get());
    let saved = saved.map_err(|_not_an_object| no_project("it isn't a JSON object".into()))?;
    // The blocks alone have no `workspace` of their own, so the whole file is the blocks.
    let workspace = saved.workspace.unwrap_or(whole);
    if !workspace.get().starts_with('{') {
        return Err(no_project("its workspace isn't a JSON object".into()));
    }
    Ok(Check {
        folder: shown,
        name,
        limit,
        parts: file.parts,
        person: file.person,
        expect: file.expect,
        workspace,
    })
}

/// Reads every check in `folder`, in the order of their folders' names. A folder inside it is a
/// check if it has a `check.toml`. `folder` can also be one check itself.
///
/// # Errors
///
/// [`PiTestError::NoChecks`] if the folder can't be looked in or has no check, and what
/// [`read_check`] gives for the first check that can't be read.
pub fn read_checks(folder: &Path) -> Result<Vec<Check>, PiTestError> {
    if folder.join(CHECK_FILE).is_file() {
        return Ok(vec![read_check(folder)?]);
    }
    let none = |detail: String| PiTestError::NoChecks {
        folder: folder.display().to_string(),
        detail,
    };
    let inside = fs::read_dir(folder).map_err(|error| none(error.to_string()))?;
    let mut folders: Vec<_> = inside
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join(CHECK_FILE).is_file())
        .collect();
    folders.sort();
    if folders.is_empty() {
        return Err(none("no folder in it has a check.toml".into()));
    }
    folders.iter().map(|folder| read_check(folder)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROJECT: &str = r#"{"blocks":{"blocks":[]}}"#;

    /// A folder of checks, each with these two files. A file left out isn't written.
    fn checks(all: &[(&str, Option<&str>, Option<&str>)]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (name, check, project) in all {
            let inside = folder.path().join(name);
            fs::create_dir_all(&inside).unwrap();
            if let Some(check) = check {
                fs::write(inside.join(CHECK_FILE), check).unwrap();
            }
            if let Some(project) = project {
                fs::write(inside.join(PROJECT_FILE), project).unwrap();
            }
        }
        folder
    }

    /// What reading one check with this `check.toml` gives.
    fn read(check: &str) -> Result<Check, PiTestError> {
        let folder = checks(&[("one", Some(check), Some(PROJECT))]);
        read_check(&folder.path().join("one"))
    }

    /// The detail of the mistake in this `check.toml`.
    fn mistake(check: &str) -> String {
        match read(check) {
            Err(PiTestError::CheckUnreadable { detail, .. }) => detail,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_good_check_is_read_with_everything_it_says() {
        let check = read(
            r#"
name = " LED blinks "
seconds = 2.5

[[parts]]
part = "LED"
socket = "D16"

[person]
do = "Watch the LED."
question = "Did the light blink three times?"

[expect]
ends = false
printed = ["on", "off"]
problem = "I can't divide by zero."

[expect.variables]
count = 3
half = 0.5
word = "hi"
done = true
numbers = [1, 2.5]
words = ["a"]
flags = [true, false]
"#,
        )
        .unwrap();
        assert_eq!(check.name, "LED blinks");
        assert!(check.folder.ends_with("one"), "{}", check.folder);
        assert_eq!(check.limit, Duration::from_millis(2_500));
        let led = Part {
            part: "LED".into(),
            socket: "D16".into(),
        };
        assert_eq!(check.parts, [led]);
        let person = check.person.unwrap();
        assert_eq!(person.to_do.as_deref(), Some("Watch the LED."));
        assert_eq!(person.question, "Did the light blink three times?");
        assert!(!check.expect.ends);
        let lines = vec!["on".to_owned(), "off".to_owned()];
        assert_eq!(check.expect.printed, Some(lines));
        assert_eq!(
            check.expect.problem.as_deref(),
            Some("I can't divide by zero.")
        );
        let wanted: Vec<(&str, Wanted)> = vec![
            ("count", Wanted::Number(3.0)),
            ("done", Wanted::Boolean(true)),
            ("flags", Wanted::Booleans(vec![true, false])),
            ("half", Wanted::Number(0.5)),
            ("numbers", Wanted::Numbers(vec![1.0, 2.5])),
            ("word", Wanted::String("hi".into())),
            ("words", Wanted::Strings(vec!["a".into()])),
        ];
        let read = check.expect.variables.iter();
        let read: Vec<(&str, Wanted)> = read
            .map(|(name, wanted)| (name.as_str(), wanted.clone()))
            .collect();
        assert_eq!(read, wanted);
        assert_eq!(check.workspace.get(), PROJECT);
    }

    #[test]
    fn a_check_that_says_only_its_name_runs_for_ten_seconds_and_must_end() {
        let check = read("name = \"Prints\"\n").unwrap();
        assert_eq!(check.limit, Duration::from_secs(10));
        assert_eq!(check.parts, []);
        assert_eq!(check.person, None);
        assert_eq!(check.expect, Expect::default());
        assert!(check.expect.ends);
    }

    #[test]
    fn a_check_with_a_mistake_says_what_to_fix() {
        assert!(
            mistake("name = ").contains("TOML"),
            "{}",
            mistake("name = ")
        );
        assert!(mistake("seconds = 3\n").contains("missing field `name`"));
        for (check, wanted) in [
            ("name = \"A\"\ncolour = 3\n", "unknown field `colour`"),
            (
                "name = \"A\"\n[expect]\nprints = []\n",
                "unknown field `prints`",
            ),
            (
                "name = \"A\"\n[person]\nquestion = \"Lit?\"\nwho = 1\n",
                "unknown field `who`",
            ),
            (
                "name = \"A\"\n[[parts]]\npart = \"LED\"\nsocket = \"D5\"\npin = 1\n",
                "unknown field `pin`",
            ),
            ("name = \"  \"\n", "name must have 1 to 30 letters"),
            (
                "name = \"A very long name for one small check\"\n",
                "name must have 1 to 30 letters",
            ),
            ("name = \"A\"\nseconds = 0\n", "seconds must be more than 0"),
            (
                "name = \"A\"\nseconds = -1\n",
                "seconds must be more than 0",
            ),
            ("name = \"A\"\nseconds = 3601\n", "at most 3600"),
            (
                "name = \"A\"\n[[parts]]\npart = \"LED\"\nsocket = \"\"\n",
                "a part needs a part and a socket",
            ),
            (
                "name = \"A\"\n[person]\nquestion = \" \"\n",
                "person needs a question",
            ),
            (
                "name = \"A\"\n[expect.variables]\nwhen = 1979-05-27\n",
                "did not match any variant",
            ),
        ] {
            let detail = mistake(check);
            assert!(detail.contains(wanted), "{check}: {detail}");
        }
    }

    #[test]
    fn a_check_without_its_files_says_which_is_missing() {
        let folder = checks(&[
            ("no-project", Some("name = \"A\"\n"), None),
            ("no-check", None, Some(PROJECT)),
            ("not-json", Some("name = \"A\"\n"), Some("{")),
            ("a-list", Some("name = \"A\"\n"), Some("[1]")),
        ]);
        let read = |name: &str| read_check(&folder.path().join(name)).unwrap_err();
        for name in ["no-project", "not-json", "a-list"] {
            let error = read(name);
            let PiTestError::ProjectUnreadable { check, detail } = &error else {
                panic!("{error:?}")
            };
            assert!(check.ends_with(name), "{check}");
            assert!(!detail.is_empty());
        }
        assert!(matches!(
            read("no-check"),
            PiTestError::CheckUnreadable { .. }
        ));
    }

    #[test]
    fn the_project_is_a_file_saved_from_the_editor_or_only_its_blocks() {
        let saved = format!("{{\"name\":\"Blinks\",\"workspace\":{PROJECT}}}\n");
        let deep = format!("{}1{}", "[".repeat(500), "]".repeat(500));
        let deep = format!("{{\"blocks\":{deep}}}");
        let folder = checks(&[
            ("saved", Some("name = \"A\"\n"), Some(&saved)),
            ("blocks", Some("name = \"A\"\n"), Some(PROJECT)),
            ("deep", Some("name = \"A\"\n"), Some(&deep)),
            (
                "odd",
                Some("name = \"A\"\n"),
                Some("{\"name\":\"Blinks\",\"workspace\":[]}"),
            ),
        ]);
        let read = |name: &str| read_check(&folder.path().join(name));
        assert_eq!(read("saved").unwrap().workspace.get(), PROJECT);
        assert_eq!(read("blocks").unwrap().workspace.get(), PROJECT);
        // A long stack of blocks is nested deeply, and is kept as it is.
        assert_eq!(read("deep").unwrap().workspace.get(), deep);
        let error = read("odd").unwrap_err();
        assert!(
            matches!(&error, PiTestError::ProjectUnreadable { detail, .. }
                if detail == "its workspace isn't a JSON object"),
            "{error:?}"
        );
    }

    #[test]
    fn checks_are_read_in_the_order_of_their_folders() {
        let named = |name: &str| format!("name = \"{name}\"\n");
        let (two, one) = (named("Two"), named("One"));
        let folder = checks(&[
            ("2-two", Some(&two), Some(PROJECT)),
            ("1-one", Some(&one), Some(PROJECT)),
            ("notes", None, None),
        ]);
        fs::write(folder.path().join("README.md"), "Checks.").unwrap();
        let read = read_checks(folder.path()).unwrap();
        let names: Vec<&str> = read.iter().map(|check| check.name.as_str()).collect();
        assert_eq!(names, ["One", "Two"]);
        // One check's own folder is a folder of one check.
        let one = read_checks(&folder.path().join("2-two")).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(one.first().unwrap().name, "Two");
    }

    #[test]
    fn a_folder_without_checks_or_with_a_bad_one_is_refused() {
        let empty = checks(&[("notes", None, Some(PROJECT))]);
        let error = read_checks(empty.path()).unwrap_err();
        assert!(matches!(error, PiTestError::NoChecks { .. }), "{error:?}");
        let missing = read_checks(&empty.path().join("nowhere")).unwrap_err();
        assert!(matches!(missing, PiTestError::NoChecks { .. }));
        let bad = checks(&[
            ("1-good", Some("name = \"A\"\n"), Some(PROJECT)),
            ("2-bad", Some("name = \"B\"\n"), None),
        ]);
        let error = read_checks(bad.path()).unwrap_err();
        assert!(matches!(error, PiTestError::ProjectUnreadable { .. }));
        let alone = read_checks(&bad.path().join("2-bad")).unwrap_err();
        assert!(matches!(alone, PiTestError::ProjectUnreadable { .. }));
    }
}
