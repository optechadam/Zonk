//! `zonk strip-helper`: lights strips of LEDs for the Zonk service, which sends it the colors. It
//! needs the Pi's memory, so the package runs it as a service of its own, `zonk-strip`, and the
//! Zonk service never gets that access.

use std::{io, path::Path, process};

use zonk_board::HardwareError;
use zonk_errors::ZonkError;
use zonk_hat::{Helper, PwmDma, STRIP_SOCKET};

use crate::{
    error::ProgramError,
    logging::{self, Notes},
};

/// Lights strips until it is stopped. First puts the PWM back as Linux had it, if the helper
/// before this one ended while a strip had it.
pub fn run() -> Result<(), ZonkError> {
    logging::set_up(Notes::All);
    let strip = PwmDma::on_this_pi();
    strip.recover();
    serve(&Helper::new(strip), Path::new(STRIP_SOCKET))
}

/// Listens at this path and lights strips for whoever connects. Darkens them when stopped.
fn serve(helper: &Helper, path: &Path) -> Result<(), ZonkError> {
    let failed = |error: io::Error| {
        ZonkError::from(HardwareError::StripUnavailable {
            socket: "PWM".into(),
            detail: format!("the strip helper at {}: {error}", path.display()),
        })
    };
    let listener = Helper::listen(path).map_err(failed)?;
    let stopping = helper.clone();
    ctrlc::set_handler(move || {
        stopping.stop();
        process::exit(0);
    })
    .map_err(|error| {
        ZonkError::from(ProgramError::CtrlCUnavailable {
            detail: error.to_string(),
        })
    })?;
    tracing::info!(path = %path.display(), "lighting strips of LEDs");
    Err(failed(helper.run(&listener)))
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        os::unix::net::UnixStream,
        thread,
        time::{Duration, Instant},
    };

    use zonk_board::Rgb;
    use zonk_hat::Lights;

    use super::*;

    /// Lights on a computer that isn't a Pi.
    struct NotAPi;

    impl Lights for NotAPi {
        fn show(&mut self, _colors: &[Rgb]) -> Result<(), String> {
            Err("not a Pi".into())
        }

        fn let_go(&mut self) {}
    }

    #[test]
    fn the_helper_answers_each_project_with_what_its_lights_said() {
        let folder = tempfile::TempDir::new().unwrap();
        let path = folder.path().join("socket");
        let listening = path.clone();
        thread::spawn(move || serve(&Helper::new(NotAPi), &listening));
        let started = Instant::now();
        let mut stream = loop {
            match UnixStream::connect(&path) {
                Ok(stream) => break stream,
                Err(error) => {
                    assert!(started.elapsed() < Duration::from_secs(5), "{error}");
                    thread::sleep(Duration::from_millis(5));
                }
            }
        };
        // One dark LED, then the answer: failed, 8 bytes, "not a Pi".
        stream.write_all(&[1, 0, 0, 0]).unwrap();
        let mut answer = [0; 10];
        stream.read_exact(&mut answer).unwrap();
        assert_eq!(answer.get(..2), Some(&[1, 8][..]));
        assert_eq!(answer.get(2..), Some(&b"not a Pi"[..]));
    }

    #[test]
    fn without_its_folder_the_helper_says_where_it_tried_to_listen() {
        let error = serve(&Helper::new(NotAPi), Path::new("/nowhere/socket")).unwrap_err();
        assert!(matches!(
            error.downcast_ref(),
            Some(HardwareError::StripUnavailable { socket, detail })
                if socket == "PWM" && detail.starts_with("the strip helper at /nowhere/socket: ")
        ));
    }
}
