//! Runs the real `zonk-pi-test` program, as a person would in a terminal.
#![expect(
    clippy::unwrap_used,
    reason = "these are test helpers, and a test that can't go on should stop"
)]

use std::{
    net::{Ipv4Addr, TcpListener},
    process::{Command, Stdio},
};

/// What the program wrote, what it wrote as an error, and whether it ended well.
fn zonk_pi_test(typed: &[&str]) -> (String, String, bool) {
    let done = Command::new(env!("CARGO_BIN_EXE_zonk-pi-test"))
        .args(typed)
        .env("ZONK_CLASS_CODE", "rocket")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (text(done.stdout), text(done.stderr), done.status.success())
}

#[test]
fn help_is_shown_and_words_it_doesnt_know_end_it_with_an_error() {
    let (said, errors, fine) = zonk_pi_test(&["help"]);
    assert!(
        said.starts_with("zonk-pi-test <address> <checks folder>"),
        "{said}"
    );
    assert_eq!(errors, "");
    assert!(fine);
    let (said, errors, fine) = zonk_pi_test(&["dance"]);
    assert_eq!(said, "");
    assert_eq!(
        errors,
        "I don't understand that. Give the Pi's address and the folder of checks. \
         Try: zonk-pi-test zonk.local checks\n  \
         bad_command hint=\"Give the Pi's address and the folder of checks. \
         Try: zonk-pi-test zonk.local checks\"\n"
    );
    assert!(!fine);
}

#[test]
fn a_pi_that_isnt_there_ends_it_with_an_error_that_never_shows_the_class_code() {
    let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = free.local_addr().unwrap().to_string();
    drop(free);
    let checks = concat!(env!("CARGO_MANIFEST_DIR"), "/../../checks");
    let (said, errors, fine) = zonk_pi_test(&[&address, checks]);
    assert_eq!(said, "");
    assert!(
        errors.starts_with(&format!("I can't reach the Pi at {address}.")),
        "{errors}"
    );
    assert!(!errors.contains("rocket"), "{errors}");
    assert!(!fine);
}
