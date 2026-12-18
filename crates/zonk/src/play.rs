//! `zonk run`: runs one saved project until it finishes or is told to stop.

use std::{
    fs,
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use zonk_board::Board;
use zonk_engine::{Next, Problem, Program, Report, Run};
use zonk_errors::ZonkError;
use zonk_hat::Hat;
use zonk_modules::{Connected, Modules};

use crate::say;

/// Runs a project file on this Pi. Ctrl+C stops it safely.
pub fn run(file: &str) -> Result<(), ZonkError> {
    let text = fs::read_to_string(file).map_err(|error| ZonkError::ProjectUnreadable {
        detail: format!("{file}: {error}"),
    })?;
    let (stop, stopped) = channel();
    ctrlc::set_handler(move || stop.send(()).unwrap_or_default()).map_err(|error| {
        ZonkError::BadCommand {
            detail: format!("Ctrl+C can't be used: {error}"),
        }
    })?;
    let seed = SystemTime::now().duration_since(UNIX_EPOCH);
    let seed = seed.map_or(0, |since| u64::from(since.subsec_nanos()));
    play(&text, seed, &Hat::open()?, &stopped, &mut say)
}

/// Runs a project on a board, telling `show` what happens.
fn play(
    text: &str,
    seed: u64,
    board: &dyn Board,
    stopped: &Receiver<()>,
    show: &mut dyn FnMut(&str) -> Result<(), ZonkError>,
) -> Result<(), ZonkError> {
    let sockets = board.sockets();
    let modules = Modules::read(&[], &sockets);
    let program = Program::read(text, &modules.catalog(&sockets)).map_err(|problem| {
        // Nothing is running yet, so a message that can't be shown changes nothing.
        drop(show(&block_line(&problem)));
        problem.error
    })?;
    let parts = program.devices.clone();
    let mut devices = Connected::new(&parts, &modules, board)?;
    let mut run = Run::new(program, seed);
    let shown = show("Running. Press Ctrl+C to stop.").and_then(|()| {
        let began = Instant::now();
        loop {
            let next = run.advance(began.elapsed(), &mut devices);
            for report in run.reports() {
                show(&report_line(&report, |device| {
                    parts.get(device).map_or("?", |part| part.socket.as_str())
                }))?;
            }
            let wait = match next {
                Next::At(at) => at.saturating_sub(began.elapsed()),
                // Nothing here sets a breakpoint or asks for a pause, so a paused
                // project only waits to be stopped, like one keeping a light on.
                Next::KeepingOn | Next::Paused => Duration::from_secs(3_600),
                Next::Finished => return Ok("Finished."),
            };
            match stopped.recv_timeout(wait) {
                Ok(()) => return Ok("Stopped."),
                // Without anyone to say stop, the project runs until it finishes.
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(wait),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    });
    // Outputs are made safe even if showing something failed.
    run.stop(&mut devices)?;
    show(shown?)
}

fn report_line<'a>(report: &Report, socket: impl Fn(usize) -> &'a str) -> String {
    match report {
        // Printing is the project's own output. Lines for the log are set in a little.
        Report::Printed(line) => line.clone(),
        Report::Wrote(line) => format!("  {line}"),
        Report::LinesSkipped | Report::PrintsSkipped => {
            "I left out some lines, because there were too many.".into()
        }
        Report::SensorBack(device) => format!("The sensor on {} answers again.", socket(*device)),
        Report::Problem(problem) => {
            format!("{}\n{}", problem.error.message(), block_line(problem))
        }
    }
}

/// The block and the details, for whoever is looking for the cause.
fn block_line(problem: &Problem) -> String {
    let block = problem.block.as_deref().unwrap_or("none");
    format!("  block={block} {}", problem.error)
}

#[cfg(test)]
mod tests {
    use zonk_board::MemoryBoard;

    use super::*;

    const LIGHT: &str = r#"{"type":"mod:led_button:set_light","id":"light",
        "fields":{"SOCKET":"D16","STATE":"on"}}"#;

    fn started(below: &str) -> String {
        format!(
            r#"{{"blocks":{{"blocks":[{{"type":"zonk_when_started","id":"top","next":{{"block":{below}}}}}]}}}}"#
        )
    }

    /// Plays a project, pressing Stop at the start if asked to. Returns what was shown.
    fn shown(text: &str, board: &MemoryBoard, stop: bool) -> (Result<(), ZonkError>, Vec<String>) {
        let (sender, stopped) = channel();
        if stop {
            sender.send(()).unwrap();
        }
        let mut lines = Vec::new();
        let result = play(text, 1, board, &stopped, &mut |line| {
            lines.push(line.to_owned());
            Ok(())
        });
        (result, lines)
    }

    #[test]
    fn a_project_runs_and_finishes() {
        let board = MemoryBoard::new();
        let log = started(
            r#"{"type":"zonk_log","id":"log","inputs":{"TEXT":{"shadow":
                {"type":"zonk_text","id":"t","fields":{"TEXT":"hello"}}}}}"#,
        );
        let (result, lines) = shown(&log, &board, false);
        assert_eq!(result, Ok(()));
        assert_eq!(
            lines,
            ["Running. Press Ctrl+C to stop.", "  hello", "Finished."]
        );
    }

    #[test]
    fn stop_turns_everything_off_and_frees_the_sockets() {
        let board = MemoryBoard::new();
        let (result, lines) = shown(&started(LIGHT), &board, true);
        assert_eq!(result, Ok(()));
        assert_eq!(lines.last().unwrap(), "Stopped.");
        assert_eq!(board.told(), ["D16 on", "D16 off"]);
        assert!(board.taken().is_empty());
    }

    #[test]
    fn everything_is_turned_off_even_if_nothing_can_be_shown() {
        let board = MemoryBoard::new();
        let (_sender, stopped) = channel();
        let broken = || ZonkError::PrintFailed {
            detail: "closed".into(),
        };
        let note = r#"{"type":"zonk_log","id":"l","inputs":{"TEXT":{"shadow":
            {"type":"zonk_number","id":"n","fields":{"NUM":1}}}}}"#;
        let text = started(&LIGHT.replacen(
            r#""id":"light","#,
            &format!(r#""id":"light","next":{{"block":{note}}},"#),
            1,
        ));
        let mut count = 0;
        let result = play(&text, 1, &board, &stopped, &mut |_| {
            count += 1;
            if count > 1 { Err(broken()) } else { Ok(()) }
        });
        assert_eq!(result, Err(broken()));
        assert_eq!(board.told(), ["D16 on", "D16 off"]);
    }

    #[test]
    fn problems_and_waits_are_handled_while_it_runs() {
        let board = MemoryBoard::new();
        let wait = r#"{"type":"zonk_wait","id":"w","inputs":{"SECONDS":{"shadow":
            {"type":"zonk_number","id":"n","fields":{"NUM":0.03}}}},"next":{"block":LIGHT}}"#;
        let text = started(&wait.replacen("LIGHT", LIGHT, 1));
        board.press("D16", false);
        let began = Instant::now();
        let (sender, stopped) = channel();
        let mut lines = Vec::new();
        let result = play(&text, 1, &board, &stopped, &mut |line| {
            lines.push(line.to_owned());
            // The light's socket breaks before its turn comes.
            board.break_socket("D16");
            Ok(())
        });
        drop(sender);
        assert!(began.elapsed() >= Duration::from_millis(30));
        assert_eq!(
            result,
            Err(ZonkError::OutputNotSafe {
                socket: "D16".into()
            })
        );
        assert!(lines[1].contains("block=light pin_failed"), "{lines:?}");
    }

    #[test]
    fn without_anyone_to_stop_it_a_project_still_finishes() {
        let board = MemoryBoard::new();
        let wait = r#"{"type":"zonk_wait","id":"w","inputs":{"SECONDS":{"shadow":
            {"type":"zonk_number","id":"n","fields":{"NUM":0.03}}}}}"#;
        let (result, lines) = shown(&started(wait), &board, false);
        assert_eq!(result, Ok(()));
        assert_eq!(lines.last().unwrap(), "Finished.");
    }

    #[test]
    fn a_mistake_names_the_block_and_starts_nothing() {
        let board = MemoryBoard::new();
        let (result, lines) = shown(&started(r#"{"type":"zonk_wait","id":"w"}"#), &board, false);
        assert_eq!(result, Err(ZonkError::EmptySlot));
        assert_eq!(lines, ["  block=w empty_slot"]);
        assert!(board.told().is_empty());
    }

    #[test]
    fn reports_are_plain_lines() {
        let line = |report| report_line(&report, |_| "D22");
        assert_eq!(
            line(Report::SensorBack(0)),
            "The sensor on D22 answers again."
        );
        assert!(line(Report::LinesSkipped).starts_with("I left out"));
        assert!(line(Report::PrintsSkipped).starts_with("I left out"));
        assert_eq!(line(Report::Printed("hello".into())), "hello");
        assert_eq!(line(Report::Wrote("note".into())), "  note");
        let problem = Problem {
            error: ZonkError::DividedByZero,
            block: None,
        };
        let shown = line(Report::Problem(problem));
        assert!(shown.starts_with("I can't divide by zero."));
        assert!(shown.ends_with("block=none divided_by_zero"));
    }
}
