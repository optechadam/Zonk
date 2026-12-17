//! Runs the real program. Nothing here touches pins, so it passes with or without a Pi.

use std::{
    io,
    process::{Command, Output},
};

fn zonk(words: &[&str]) -> io::Result<Output> {
    let mut program = Command::new(env!("CARGO_BIN_EXE_zonk"));
    program.args(words).output()
}

#[test]
fn without_words_it_says_what_it_is() {
    let output = zonk(&[]).unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("zonk ") && text.contains("License: AGPL-3.0-or-later"));
}

#[test]
fn mistakes_are_explained_and_fail() {
    for (words, message) in [
        (vec!["dance"], "I don't understand that."),
        (vec!["test", "dance"], "I don't understand that."),
        (vec!["run"], "I don't understand that."),
        (
            vec!["run", "no-such-project.json"],
            "I can't read this project.",
        ),
    ] {
        let output = zonk(&words).unwrap();
        assert_eq!(output.status.code(), Some(1), "{words:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.starts_with(message), "{text}");
        assert!(output.stdout.is_empty());
    }
}
