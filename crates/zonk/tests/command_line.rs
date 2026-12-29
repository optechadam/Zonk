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

/// Each program in a terminal turns down such a word with a sentence of its own.
#[test]
fn a_word_that_isnt_text_names_zonk_help() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let output = Command::new(env!("CARGO_BIN_EXE_zonk"))
        .arg(OsStr::from_bytes(b"\xff"))
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "I don't understand that. One of the words isn't text I can read. Try: zonk help\n  \
         bad_command hint=\"One of the words isn't text I can read. Try: zonk help\"\n"
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn without_words_it_says_its_version_license_and_source_word_for_word() {
    let output = zonk(&[]).unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!(
            "zonk {}\nLicense: AGPL-3.0-or-later\nSource: https://github.com/optechadam/Zonk\n",
            env!("CARGO_PKG_VERSION")
        )
    );
}

/// `zonk-lessons check`, on a teacher's computer, says the same lines for this pathway, word
/// for word: its own program test has them too.
#[test]
fn lessons_check_says_each_problem_and_fails_with_how_many() {
    let folder = tempfile::tempdir().unwrap();
    let week = folder.path().join("Week");
    fs::create_dir_all(week.join("Day")).unwrap();
    fs::write(week.join("Pathway.md"), "---\ntitle: Week\n---\n").unwrap();
    fs::write(week.join("Day/One.md"), "See [[Nowhere]].").unwrap();
    let output = zonk(&["lessons", "check", week.to_str().unwrap()]).unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Day/One.md, line 1: the link [[Nowhere]] goes to no lesson\n"
    );
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "I found 1 problem in the pathway. Fix them, then check it again.\n  pathway_problems count=1\n"
    );
    assert_eq!(output.status.code(), Some(1));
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

/// The exit code for settings that can't be used. systemd doesn't start Zonk again after it.
const SETTINGS_UNUSABLE: i32 = 78;

#[test]
fn serve_explains_settings_it_cannot_read() {
    let output = zonk(&["serve", "--config", "no-such-settings.toml"]).unwrap();
    assert_eq!(output.status.code(), Some(SETTINGS_UNUSABLE));
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("no-such-settings.toml"), "{text}");
}

/// A mistake in the settings, or in what was typed after `zonk serve`, ends it with a code of its
/// own, and says what is wrong as before.
#[test]
fn serve_settings_and_options_it_cannot_use_have_their_own_exit_code() {
    let folder = tempfile::tempdir().unwrap();
    let broken = folder.path().join("zonk.toml");
    fs::write(&broken, "port = \"eighty\"\n").unwrap();
    let unknown = folder.path().join("unknown.toml");
    fs::write(&unknown, "colour = \"blue\"\n").unwrap();
    let broken = broken.to_str().unwrap();
    let unknown = unknown.to_str().unwrap();
    let read_it = |file: &str| format!("I can't read the settings in {file}. Ask your teacher");
    for (words, message) in [
        (vec!["serve", "--config", broken], read_it(broken)),
        (vec!["serve", "--config", unknown], read_it(unknown)),
        (
            vec!["serve", "--config", folder.path().to_str().unwrap()],
            read_it(folder.path().to_str().unwrap()),
        ),
        (
            vec!["serve", "--listen", "nowhere"],
            "I don't understand that.".into(),
        ),
        (vec!["serve", "--colour"], "I don't understand that.".into()),
        (vec!["serve", "--config"], "I don't understand that.".into()),
        (
            vec!["serve", "zonk.toml"],
            "I don't understand that.".into(),
        ),
    ] {
        let output = zonk(&words).unwrap();
        assert_eq!(output.status.code(), Some(SETTINGS_UNUSABLE), "{words:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.starts_with(&message), "{words:?}: {text}");
        // The second line has the details, for the log.
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(output.stdout.is_empty());
    }
}

/// Another program on the port may be gone soon, so this is a failure like any other, and
/// systemd tries again.
#[test]
fn serve_on_a_port_that_is_taken_fails_as_usual() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let folder = tempfile::tempdir().unwrap();
    let settings = folder.path().join("zonk.toml");
    let text = format!(
        "port = {port}\naddress = \"127.0.0.1\"\ndata_folder = {0:?}\nteacher_folder = {0:?}\n",
        folder.path()
    );
    fs::write(&settings, text).unwrap();
    let output = zonk(&["serve", "--config", settings.to_str().unwrap()]).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8(output.stderr).unwrap();
    let message = format!("I can't put the editor on port {port}. Something else may be using it.");
    assert!(text.starts_with(&message), "{text}");
    drop(taken);
}
