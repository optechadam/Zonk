//! A lesson, as the guide's sections and pathways' notes both become, and what the two readers
//! share to make one.

use serde_json::{Value as Json, json};

use zonk_blocks::Samples;

/// One section of the guide, or one note of a pathway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    /// Its name in links, made from its title.
    pub slug: String,
    /// Its title, as the list shows it.
    pub title: String,
    /// What it says, as HTML.
    pub html: String,
    /// The address of the project it starts from, if a pathway's lesson names one. The guide's
    /// lessons have none.
    pub starter: Option<String>,
}

/// The words of the blocks in `blocks`, the editor's list, for reading samples.
#[must_use]
pub fn samples_of(blocks: &Json) -> Samples {
    let definitions = blocks.get("blocks").and_then(Json::as_array);
    Samples::new(definitions.map(Vec::as_slice).unwrap_or_default())
}

impl Lesson {
    /// The lesson as `/api/lessons` gives it.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut lesson = json!({"slug": self.slug, "title": self.title, "html": self.html});
        if let (Some(starter), Some(lesson)) = (&self.starter, lesson.as_object_mut()) {
            lesson.insert("starter".into(), json!(starter));
        }
        lesson
    }
}

/// A title as a link name: small letters and digits, with a dash between words.
#[must_use]
pub fn slug(title: &str) -> String {
    // The way GitHub names a heading, so a link in the guide works there and here.
    title
        .trim()
        .chars()
        .filter(|letter| letter.is_alphanumeric() || matches!(letter, ' ' | '-' | '_'))
        .flat_map(char::to_lowercase)
        .map(|letter| if letter == ' ' { '-' } else { letter })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_made_as_github_makes_them() {
        assert_eq!(
            slug("When something isn't right"),
            "when-something-isnt-right"
        );
        assert_eq!(slug("Copy, rename and delete"), "copy-rename-and-delete");
        assert_eq!(slug("  2 parts  "), "2-parts");
        assert_eq!(slug("Speed - up"), "speed---up");
    }
}
