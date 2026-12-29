//! `zonk-pi-test <address> <checks folder>`: runs each check on a real Pi and asks a person
//! what happened. Everything but the real terminal, Ctrl+C and the class code is in the
//! library.

use std::{
    env, io,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use zonk_errors::{
    ZonkError,
    command::{end, read_words},
};
use zonk_pi_test::{
    PiTestError,
    command::{CLASS_CODE_VARIABLE, class_code, run},
    person::typed_lines,
    words,
};

fn main() -> ExitCode {
    end(checked())
}

fn checked() -> Result<(), ZonkError> {
    let typed = read_words(env::args_os().skip(1), words::WORD_NOT_TEXT)?;
    let typed: Vec<&str> = typed.iter().map(String::as_str).collect();
    // Ctrl+C only asks to stop, so the project that is running is stopped and removed first.
    let stop = Arc::new(AtomicBool::new(false));
    let asked_to_stop = Arc::clone(&stop);
    ctrlc::set_handler(move || asked_to_stop.store(true, Ordering::Relaxed)).map_err(|error| {
        PiTestError::CtrlCNotSet {
            detail: error.to_string(),
        }
    })?;
    let lines = typed_lines(io::BufReader::new(io::stdin()), Arc::clone(&stop));
    let ask = |prompt: &str| rpassword::prompt_password(prompt);
    let code = || class_code(env::var(CLASS_CODE_VARIABLE).ok(), ask);
    run(&typed, &mut io::stdout(), lines, code, &stop)
}
