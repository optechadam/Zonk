//! Pathways for tests, here and in the web server's.

use crate::PathwayFiles;

/// The pathway `Club week`, with these notes, by path and text, and no pictures or projects.
#[must_use]
pub fn files(notes: &[(&str, &str)]) -> PathwayFiles {
    PathwayFiles {
        id: "Club week".into(),
        notes: notes
            .iter()
            .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
            .collect(),
        pictures: Vec::new(),
        projects: Vec::new(),
    }
}

/// A `Pathway.md` with every property.
pub const ABOUT_NOTE: &str = "---\ntitle: \"Our club week\"\nauthor: Ms Lee\nlicense: CC BY-SA 4.0\nzonk: \"0.4\"\nmodules:\n  - buzzer\n  - led_button\ntags: [zonk, club]\n---\nFive days of Zonk.\n";

/// A pathway whose lessons name projects to start from: two that are there, by name and by
/// path, none, one that isn't there, and two that aren't saved projects.
#[must_use]
pub fn with_starters() -> PathwayFiles {
    let mut files = files(&[
        ("Pathway.md", ABOUT_NOTE),
        (
            "1 Day/1 Blink.md",
            "---\nstarter: Blink.json\n---\nWords.\n",
        ),
        (
            "1 Day/2 Bell.md",
            "---\ntitle: Bell\nstarter: starters/Door bell\n---\nWords.\n",
        ),
        ("1 Day/3 Plain.md", "Words.\n"),
        ("1 Day/4 Gone.md", "---\nstarter: Nowhere.json\n---\n"),
        (
            "1 Day/5 Broken.md",
            "---\ntitle: Broken\nstarter: Broken.json\n---\n",
        ),
        ("1 Day/6 List.md", "---\nstarter: \"[[List.json]]\"\n---\n"),
    ]);
    files.projects = [
        ("attachments/Blink.json", r#"{"blocks":{"blocks":[]}}"#),
        (
            "starters/Door bell.JSON",
            r#"{"format":2,"name":"Bell","workspace":{"variables":[]}}"#,
        ),
        ("attachments/Broken.json", "{\"blo"),
        ("attachments/List.json", "[1]"),
    ]
    .map(|(path, text)| (path.to_owned(), text.to_owned()))
    .to_vec();
    files
}
