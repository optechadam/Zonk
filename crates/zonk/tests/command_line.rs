//! Runs the real program. Nothing here uses a pin, so it passes with or without a Pi.

use std::{
    fs,
    io::{self, BufRead, BufReader},
    process::{Command, Output, Stdio},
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

/// A word that isn't UTF-8, which a Linux file name can be, is refused like any other mistake.
#[test]
fn a_word_that_isnt_text_is_explained_and_fails() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    for words in [&[&b"\xff"[..]][..], &[b"run", b"project-\xff.json"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_zonk"))
            .args(words.iter().map(|word| OsStr::from_bytes(word)))
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{words:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(
            text.starts_with("I don't understand that. One of the words isn't text I can read."),
            "{text}"
        );
    }
}

/// Both ways of stopping it: Ctrl+C, and the signal that systemd sends.
#[test]
fn serve_opens_the_editor_until_it_is_stopped() {
    for signal in ["-INT", "-TERM"] {
        let folder = tempfile::tempdir().unwrap();
        let settings = folder.path().join("zonk.toml");
        let text = format!(
            "port = 0\naddress = \"127.0.0.1\"\ndata_folder = {0:?}\nteacher_folder = {0:?}\n",
            folder.path()
        );
        fs::write(&settings, text).unwrap();
        let mut program = Command::new(env!("CARGO_BIN_EXE_zonk"))
            .args(["serve", "--config"])
            .arg(&settings)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(program.stdout.take().unwrap()).lines();
        let line = lines
            .map_while(Result::ok)
            .find(|line| line.starts_with("The editor is ready on port "))
            .unwrap();
        let port: u16 = line
            .trim_start_matches("The editor is ready on port ")
            .split('.')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let page = ureq::get(format!("http://127.0.0.1:{port}/"))
            .call()
            .unwrap();
        let page = page.into_body().read_to_string().unwrap();
        assert!(page.contains("ZONK!"));
        let stop = Command::new("kill")
            .args([signal, &program.id().to_string()])
            .status();
        assert!(stop.unwrap().success());
        assert!(program.wait().unwrap().success(), "{signal}");
    }
}

#[test]
fn serve_says_that_only_this_computer_can_open_the_editor() {
    let folder = tempfile::tempdir().unwrap();
    let settings = folder.path().join("zonk.toml");
    let text = format!(
        "port = 0\ndata_folder = {0:?}\nteacher_folder = {0:?}\n",
        folder.path()
    );
    fs::write(&settings, text).unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_zonk"))
        .args(["serve", "--config"])
        .arg(&settings)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(program.stdout.take().unwrap()).lines();
    let found = lines
        .map_while(Result::ok)
        .find(|line| line.contains("can open it"));
    program.kill().unwrap();
    program.wait().unwrap();
    assert!(found.unwrap().starts_with("Only this computer"));
}

#[test]
fn serve_explains_settings_it_cannot_read() {
    let output = zonk(&["serve", "--config", "no-such-settings.toml"]).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("no-such-settings.toml"), "{text}");
}
