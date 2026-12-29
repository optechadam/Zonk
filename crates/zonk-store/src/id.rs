//! The ID that names a project, and its folder.

use std::{borrow::Borrow, fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::StoreError;

/// How many hexadecimal digits an ID has.
const DIGITS: usize = 32;

/// A project's ID: 32 lowercase hexadecimal digits, chosen at random. It is only made through a
/// check, so it is always safe to use as a folder name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProjectId(String);

impl ProjectId {
    /// A new ID, chosen at random.
    pub fn random() -> Result<Self, StoreError> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(no_random)?;
        Ok(Self(format!("{:032x}", u128::from_be_bytes(bytes))))
    }

    /// The ID as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The error when the system gives no random numbers for a new ID.
fn no_random(error: getrandom::Error) -> StoreError {
    StoreError::no_random("a new project's ID", error)
}

impl FromStr for ProjectId {
    type Err = StoreError;

    /// `ProjectMissing` if it isn't an ID, because no project can have it.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let is_id = text.len() == DIGITS
            && text
                .bytes()
                .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'));
        if is_id {
            Ok(Self(text.to_owned()))
        } else {
            Err(StoreError::ProjectMissing)
        }
    }
}

impl TryFrom<String> for ProjectId {
    type Error = StoreError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<ProjectId> for String {
    fn from(id: ProjectId) -> Self {
        id.0
    }
}

impl Borrow<str> for ProjectId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for ProjectId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use zonk_errors::Problem;

    use super::*;

    const GOOD: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn an_id_is_32_lowercase_hexadecimal_digits() {
        let id: ProjectId = GOOD.parse().unwrap();
        assert_eq!(id.as_str(), GOOD);
        assert_eq!(id.to_string(), GOOD);
        assert_eq!(String::from(id), GOOD);
    }

    #[test]
    fn anything_else_is_no_project() {
        for text in [
            "",
            "0123456789abcdef0123456789abcde",
            "0123456789abcdef0123456789abcdef0",
            "0123456789ABCDEF0123456789abcdef",
            "0123456789abcdef0123456789abcdeg",
            "../../../../../../../../etc/zonk",
            "0123456789abcdef/123456789abcdef",
            "0123456789abcdef0123456789abcdé",
        ] {
            assert!(
                matches!(text.parse::<ProjectId>(), Err(StoreError::ProjectMissing)),
                "{text:?}"
            );
        }
    }

    #[test]
    fn random_ids_are_ids_and_differ() {
        let one = ProjectId::random().unwrap();
        let other = ProjectId::random().unwrap();
        assert_eq!(one.as_str().parse::<ProjectId>().unwrap(), one);
        assert_ne!(one, other);
    }

    #[test]
    fn no_random_numbers_for_an_id_is_not_blamed_on_the_sd_card() {
        let error = no_random(getrandom::Error::UNSUPPORTED);
        assert_eq!(error.code(), "no_random");
        assert_eq!(
            error.to_string(),
            format!(
                "no_random what=\"a new project's ID\" detail={:?}",
                getrandom::Error::UNSUPPORTED.to_string()
            )
        );
        assert!(!error.message().contains("SD card"), "{}", error.message());
    }

    #[test]
    fn an_id_is_checked_when_it_is_read() {
        let id: ProjectId = serde_json::from_str(&format!("{GOOD:?}")).unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), format!("{GOOD:?}"));
        assert!(serde_json::from_str::<ProjectId>("\"../x\"").is_err());
    }
}
