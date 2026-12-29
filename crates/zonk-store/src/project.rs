//! What is saved for one project.

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use zonk_errors::{MOST_PROJECT_BYTES, ProjectError, ZonkError};

use crate::{ProjectId, StoreError, stamp::Stamp};

/// The newest format this Zonk can write. In format 1 a project was one file; from format 2 its
/// settings and its blocks are a file each, so changing a setting never rewrites the blocks.
pub(crate) const FORMAT: u32 = 2;
/// The longest name a project can have, in letters. The pages have the same number.
pub const LONGEST_NAME: usize = 40;

/// A project and its blocks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    /// The format of its files.
    pub format: u32,
    /// The ID, which never changes.
    pub id: ProjectId,
    /// The name the kid chose.
    pub name: String,
    /// Goes up each time the blocks are saved.
    pub revision: u64,
    /// Whether it runs when the Pi turns on.
    #[serde(default)]
    pub start_with_pi: bool,
    /// Its place in the order that projects start in. The first one switched on comes first.
    #[serde(default)]
    pub start_place: u64,
    /// The checkpoint made when it was last run with ZONK!.
    #[serde(default)]
    pub last_run: Option<u64>,
    /// When its blocks last changed.
    #[serde(default)]
    pub changed: Stamp,
    /// Exactly what Blockly saved. It is never taken apart here, so nothing in it can be lost.
    pub workspace: Box<RawValue>,
}

/// What a project's settings file holds: everything that changes without its blocks changing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Settings {
    /// The format of the project's files.
    pub(crate) format: u32,
    /// The ID, which never changes.
    pub(crate) id: ProjectId,
    /// The name the kid chose.
    pub(crate) name: String,
    /// Whether it runs when the Pi turns on.
    #[serde(default)]
    pub(crate) start_with_pi: bool,
    /// Its place in the order that projects start in.
    #[serde(default)]
    pub(crate) start_place: u64,
    /// The checkpoint made when it was last run with ZONK!.
    #[serde(default)]
    pub(crate) last_run: Option<u64>,
}

/// What a project's blocks file holds: the blocks, and what changes only when they do.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Blocks {
    /// Goes up each time the blocks are saved.
    pub(crate) revision: u64,
    /// When the blocks last changed.
    #[serde(default)]
    pub(crate) changed: Stamp,
    /// Exactly what Blockly saved.
    pub(crate) workspace: Box<RawValue>,
}

/// A project without its blocks, for lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    /// The ID.
    pub id: ProjectId,
    /// The name.
    pub name: String,
    /// Goes up each time the blocks are saved.
    pub revision: u64,
    /// Whether it runs when the Pi turns on.
    pub start_with_pi: bool,
    /// Its place in the order that projects start in.
    #[serde(skip)]
    pub start_place: u64,
    /// The checkpoint made when it was last run with ZONK!.
    pub last_run: Option<u64>,
    /// When its blocks last changed.
    pub changed: Stamp,
    /// Whether it can only be looked at, because a newer Zonk made it.
    pub read_only: bool,
}

impl Project {
    /// A project from its two files.
    pub(crate) fn from_files(settings: Settings, blocks: Blocks) -> Self {
        Self {
            format: settings.format,
            id: settings.id,
            name: settings.name,
            revision: blocks.revision,
            start_with_pi: settings.start_with_pi,
            start_place: settings.start_place,
            last_run: settings.last_run,
            changed: blocks.changed,
            workspace: blocks.workspace,
        }
    }

    /// What goes in its settings file.
    pub(crate) fn settings(&self) -> Settings {
        Settings {
            format: self.format,
            id: self.id.clone(),
            name: self.name.clone(),
            start_with_pi: self.start_with_pi,
            start_place: self.start_place,
            last_run: self.last_run,
        }
    }

    /// What goes in its blocks file.
    pub(crate) fn blocks(&self) -> Blocks {
        Blocks {
            revision: self.revision,
            changed: self.changed,
            workspace: self.workspace.clone(),
        }
    }

    /// The project without its blocks.
    #[must_use]
    pub fn summary(&self) -> Summary {
        Summary {
            id: self.id.clone(),
            name: self.name.clone(),
            revision: self.revision,
            start_with_pi: self.start_with_pi,
            start_place: self.start_place,
            last_run: self.last_run,
            changed: self.changed,
            read_only: self.format > FORMAT,
        }
    }
}

/// Checks that some text is one JSON object of a reasonable size, and keeps it as it is.
pub(crate) fn read_workspace(text: &str) -> Result<Box<RawValue>, ZonkError> {
    if text.len() > MOST_PROJECT_BYTES {
        let detail = format!("{} bytes", text.len());
        return Err(ProjectError::TooBig { detail }.into());
    }
    let unreadable = |detail: String| ZonkError::from(ProjectError::Unreadable { detail });
    let workspace: Box<RawValue> =
        serde_json::from_str(text).map_err(|error| unreadable(error.to_string()))?;
    if workspace.get().starts_with('{') {
        Ok(workspace)
    } else {
        Err(unreadable("the workspace isn't an object".into()))
    }
}

/// Tidies a name. `BadName` if nothing is left or it is too long.
pub(crate) fn read_name(name: &str) -> Result<String, StoreError> {
    let words: Vec<&str> = name
        .split(|letter: char| letter.is_whitespace() || letter.is_control())
        .filter(|word| !word.is_empty())
        .collect();
    let name = words.join(" ");
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        Err(StoreError::BadName { most: LONGEST_NAME })
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_its_settings_and_its_blocks_with_nothing_in_both() {
        let project = Project {
            format: FORMAT,
            id: "000000000000000000000000000000a1".parse().unwrap(),
            name: "Alarm".into(),
            revision: 7,
            start_with_pi: true,
            start_place: 3,
            last_run: Some(4),
            changed: Stamp::now(),
            workspace: read_workspace(r#"{"v": 1}"#).unwrap(),
        };
        let settings = serde_json::to_string(&project.settings()).unwrap();
        assert_eq!(
            settings,
            r#"{"format":2,"id":"000000000000000000000000000000a1","name":"Alarm","start_with_pi":true,"start_place":3,"last_run":4}"#
        );
        let blocks = serde_json::to_string(&project.blocks()).unwrap();
        let read: serde_json::Value = serde_json::from_str(&blocks).unwrap();
        let mut keys: Vec<&String> = read.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["changed", "revision", "workspace"]);
        let again = Project::from_files(
            serde_json::from_str(&settings).unwrap(),
            serde_json::from_str(&blocks).unwrap(),
        );
        assert_eq!(again.summary(), project.summary());
        assert_eq!(again.workspace.get(), r#"{"v": 1}"#);
    }

    #[test]
    fn names_are_tidied_and_checked() {
        assert_eq!(read_name("  Motion \n alarm ").unwrap(), "Motion alarm");
        assert_eq!(read_name(&"é".repeat(40)).unwrap().chars().count(), 40);
        for bad in ["", " \t ", &"x".repeat(41)] {
            assert_eq!(read_name(bad), Err(StoreError::BadName { most: 40 }));
        }
    }

    #[test]
    fn a_workspace_must_be_one_object() {
        assert_eq!(
            read_workspace(r#" {"a": 1} "#).unwrap().get(),
            r#"{"a": 1}"#
        );
        for bad in ["", "[]", "7", "{", "{} {}"] {
            let result = read_workspace(bad);
            assert!(matches!(
                result
                    .as_ref()
                    .map_err(ZonkError::downcast_ref::<ProjectError>),
                Err(Some(ProjectError::Unreadable { .. }))
            ));
        }
        let padded = |bytes: usize| format!(r#"{{"a":1}}{}"#, " ".repeat(bytes - 7));
        let fits = padded(MOST_PROJECT_BYTES);
        assert_eq!(read_workspace(&fits).unwrap().get(), r#"{"a":1}"#);
        let big = padded(MOST_PROJECT_BYTES + 1);
        let result = read_workspace(&big);
        assert!(matches!(
            result
                .as_ref()
                .map_err(ZonkError::downcast_ref::<ProjectError>),
            Err(Some(ProjectError::TooBig { .. }))
        ));
    }

    #[test]
    fn deep_nesting_is_kept_without_taking_it_apart() {
        let deep = format!("{}1{}", "{\"a\":".repeat(100_000), "}".repeat(100_000));
        assert_eq!(read_workspace(&deep).unwrap().get(), deep);
    }
}
