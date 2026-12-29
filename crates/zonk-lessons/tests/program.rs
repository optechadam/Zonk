//! Runs the real `zonk-lessons` program, as a teacher would in a terminal.
#![expect(
    clippy::unwrap_used,
    reason = "these are test helpers, and a test that can't go on should stop"
)]

use std::{fs, process::Command};

/// What the program wrote, what it wrote as an error, and whether it ended well.
fn zonk_lessons(typed: &[&str]) -> (String, String, bool) {
    let done = Command::new(env!("CARGO_BIN_EXE_zonk-lessons"))
        .args(typed)
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (text(done.stdout), text(done.stderr), done.status.success())
}

#[test]
fn the_example_pathway_checks_with_no_problems() {
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../pathways/example");
    let (said, errors, fine) = zonk_lessons(&["check", example]);
    assert_eq!(
        said, "No problems found in 3 tabs and 9 lessons.\n",
        "{errors}"
    );
    assert!(fine);
}

#[test]
fn problems_end_the_program_with_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let week = folder.path().join("Week");
    fs::create_dir_all(week.join("Day")).unwrap();
    fs::write(week.join("Pathway.md"), "---\ntitle: Week\n---\n").unwrap();
    fs::write(week.join("Day/One.md"), "See [[Nowhere]].").unwrap();
    let (said, errors, fine) = zonk_lessons(&["check", week.to_str().unwrap()]);
    assert_eq!(
        said,
        "Day/One.md, line 1: the link [[Nowhere]] goes to no lesson\n"
    );
    assert_eq!(
        errors,
        "I found 1 problem in the pathway. Fix them, then check it again.\n  pathway_problems count=1\n"
    );
    assert!(!fine);
    let (_, errors, fine) = zonk_lessons(&["dance"]);
    assert!(
        errors.starts_with("I don't understand that. Try: zonk-lessons help"),
        "{errors}"
    );
    assert!(!fine);
}

/// Such a word is turned down with this program's own sentence, which names `zonk-lessons`.
#[cfg(unix)]
#[test]
fn a_word_that_isnt_text_names_zonk_lessons_help() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let done = Command::new(env!("CARGO_BIN_EXE_zonk-lessons"))
        .args([OsStr::new("check"), OsStr::from_bytes(b"week-\xff.zip")])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(done.stderr).unwrap(),
        "I don't understand that. One of the words isn't text I can read. Try: zonk-lessons help\n  \
         bad_command hint=\"One of the words isn't text I can read. Try: zonk-lessons help\"\n"
    );
    assert!(done.stdout.is_empty());
    assert!(!done.status.success());
}
