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

use zonk_errors::{CommandError, ZonkError};
use zonk_pi_test::{
    PiTestError,
    command::{CLASS_CODE_VARIABLE, class_code, run},
    person::typed_lines,
    words,
};

fn main() -> ExitCode {
    match checked() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}\n  {error}", error.message());
            ExitCode::FAILURE
        }
    }
}

fn checked() -> Result<(), ZonkError> {
    let typed = env::args_os().skip(1).map(|word| word.into_string());
    let typed: Result<Vec<String>, _> = typed.collect();
    let typed = typed.map_err(|_not_text| CommandError::BadCommand {
        hint: words::WORD_NOT_TEXT.into(),
    })?;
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
