//! `zonk run`: runs one saved project until it finishes or is told to stop. It runs through the
//! same runner as the editor, and shows the same words.

use std::{
    collections::BTreeSet,
    fs,
    io::{self, BufRead},
    sync::{
        Arc,
        mpsc::{Receiver, TryRecvError, channel},
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

use zonk_board::Board;
use zonk_engine::Problem;
use zonk_errors::{ProjectError, ZonkError, words};
use zonk_hat::Hat;
use zonk_modules::Modules;
use zonk_runner::{Caller, Request, RunOf, Runner, StartedBy, StoppedBy, watch};

use crate::{
    error::ProgramError,
    logging::{self, Notes},
    say,
};

/// What the person at the terminal did.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Heard {
    /// Pressed Ctrl+C.
    Stop,
    /// Typed a line and pressed Enter, to answer "ask".
    Line(String),
    /// Nothing more can be typed.
    Closed,
}

/// Runs a project file on this Pi. Ctrl+C stops it safely, and lines typed answer "ask".
pub fn run(file: &str) -> Result<(), ZonkError> {
    // What the board warns about goes to standard error, apart from what the project prints.
    logging::set_up(Notes::Warnings);
    let text = fs::read_to_string(file).map_err(|error| ProjectError::Unreadable {
        detail: format!("{file}: {error}"),
    })?;
    let (stop, heard) = channel();
    let typed = stop.clone();
    ctrlc::set_handler(move || stop.send(Heard::Stop).unwrap_or_default()).map_err(|error| {
        ZonkError::from(ProgramError::CtrlCUnavailable {
            detail: error.to_string(),
        })
    })?;
    // Ends with the program. Reading stops at the end of the input, or when nobody listens.
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if typed.send(Heard::Line(line)).is_err() {
                return;
            }
        }
        typed.send(Heard::Closed).unwrap_or_default();
    });
    let seed = SystemTime::now().duration_since(UNIX_EPOCH);
    let seed = seed.map_or(0, |since| u64::from(since.subsec_nanos()));
    play(&text, seed, Arc::new(Hat::open()?), &heard, &mut say)
}

/// Runs a project on a board, telling `show` what happens.
fn play(
    text: &str,
    seed: u64,
    board: Arc<dyn Board>,
    heard: &Receiver<Heard>,
    show: &mut dyn FnMut(&str) -> Result<(), ZonkError>,
) -> Result<(), ZonkError> {
    let sockets = board.sockets();
    let modules = Modules::read(&[], &sockets);
    // The terminal hears of an output that may still be on, and `zonk run` fails then.
    let runner = Runner::new(Ok(board), modules, &sockets, || {});
    let events = runner.listen();
    let request = Request {
        // A file run from the terminal is no saved project, and runs alone.
        of: &RunOf::Terminal,
        name: "This project",
        workspace: text,
        by: StartedBy::Terminal,
        caller: &Caller::Terminal,
        seed,
        breakpoints: &BTreeSet::new(),
        slow: None,
    };
    let run = runner.start(request).map_err(|refused| {
        // Nothing is running yet, so a message that can't be shown changes nothing.
        drop(show(&block_line(&refused.problem)));
        refused.problem.error
    })?;
    let mut closed = false;
    let mut look = || {
        loop {
            match heard.try_recv() {
                Ok(Heard::Stop) => runner.stop(run, StoppedBy::Stop, &Caller::Terminal),
                Ok(Heard::Line(line)) => runner.answer(run, line),
                Ok(Heard::Closed) | Err(TryRecvError::Disconnected) => {
                    closed = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        // Nobody is left to answer, so it would wait for ever.
        let live = runner.live(&RunOf::Terminal);
        let asking = live
            .and_then(|live| live.inside)
            .and_then(|inside| inside.asking);
        if closed && asking.is_some() {
            runner.stop(run, StoppedBy::NothingToAnswer, &Caller::Terminal);
        }
    };
    let watched = show(words::RUNNING_IN_THE_TERMINAL)
        .and_then(|()| watch(&events, &RunOf::Terminal, show, &mut look));
    // Outputs are made safe even if showing something failed.
    runner.shut_down()?;
    if watched?.not_safe {
        return Err(ProgramError::LeftOn.into());
    }
    Ok(())
}

/// The block and the details, for whoever is looking for the cause.
fn block_line(problem: &Problem) -> String {
    let block = problem.block.as_deref().unwrap_or("none");
    format!("  block={block} {}", problem.error)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use zonk_board::{HardwareError, MemoryBoard};
    use zonk_engine::{BlockError, fixtures::started};
    use zonk_errors::CommandError;

    use super::*;

    const LIGHT: &str = r#"{"type":"mod:led_button:set_light","id":"light",
        "fields":{"SOCKET":"D16","STATE":"on"}}"#;

    /// Plays a project, pressing Stop at the start if asked to. Returns what was shown.
    fn shown(text: &str, board: &MemoryBoard, stop: bool) -> (Result<(), ZonkError>, Vec<String>) {
        let (sender, stopped) = channel();
        if stop {
            sender.send(Heard::Stop).unwrap();
        }
        let mut lines = Vec::new();
        let result = play(text, 1, Arc::new(board.clone()), &stopped, &mut |line| {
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
    fn a_warning_from_the_board_is_noted_apart_from_what_the_project_prints() {
        let noted = crate::logging::testing::catch(Notes::Warnings);
        let board = MemoryBoard::new();
        let (sender, stopped) = channel();
        // The light's socket breaks once it is on, so it can't be turned off at the end.
        let broken = board.clone();
        let mut lines = Vec::new();
        let result = play(
            &started(LIGHT),
            1,
            Arc::new(board.clone()),
            &stopped,
            &mut |line| {
                if line.starts_with("Running") {
                    while broken.told().is_empty() {
                        thread::sleep(Duration::from_millis(5));
                    }
                    broken.break_socket("D16");
                    sender.send(Heard::Stop).unwrap();
                }
                lines.push(line.to_owned());
                Ok(())
            },
        );
        assert_eq!(result, Err(ProgramError::LeftOn.into()));
        let notes = noted.text();
        assert!(notes.contains("WARN"), "{notes}");
        assert!(notes.contains("a part couldn't be made safe"), "{notes}");
        assert!(notes.contains("D16"), "{notes}");
        // What the project's watcher is shown has none of it.
        assert!(!lines.is_empty());
        for line in &lines {
            assert!(
                !line.contains("WARN") && !line.contains("made safe"),
                "{line}"
            );
        }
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
    fn blocks_done_with_a_light_on_say_how_to_stop_and_ctrl_c_stops_them() {
        let board = MemoryBoard::new();
        let (sender, heard) = channel();
        let mut lines = Vec::new();
        let result = play(
            &started(LIGHT),
            1,
            Arc::new(board.clone()),
            &heard,
            &mut |line| {
                if line == words::STILL_ON_IN_THE_TERMINAL {
                    sender.send(Heard::Stop).unwrap();
                }
                lines.push(line.to_owned());
                Ok(())
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(
            lines,
            [
                words::RUNNING_IN_THE_TERMINAL,
                words::STILL_ON_IN_THE_TERMINAL,
                "Stopped."
            ]
        );
        assert_eq!(board.told(), ["D16 on", "D16 off"]);
    }

    #[test]
    fn everything_is_turned_off_even_if_nothing_can_be_shown() {
        let board = MemoryBoard::new();
        let (_sender, stopped) = channel();
        let broken = || {
            ZonkError::from(CommandError::PrintFailed {
                detail: "closed".into(),
            })
        };
        let note = r#"{"type":"zonk_log","id":"l","inputs":{"TEXT":{"shadow":
            {"type":"zonk_number","id":"n","fields":{"NUM":1}}}}}"#;
        let text = started(&LIGHT.replacen(
            r#""id":"light","#,
            &format!(r#""id":"light","next":{{"block":{note}}},"#),
            1,
        ));
        let mut count = 0;
        let result = play(&text, 1, Arc::new(board.clone()), &stopped, &mut |_| {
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
        let result = play(&text, 1, Arc::new(board.clone()), &stopped, &mut |line| {
            lines.push(line.to_owned());
            // The light's socket breaks before its turn comes.
            board.break_socket("D16");
            Ok(())
        });
        drop(sender);
        assert!(began.elapsed() >= Duration::from_millis(30));
        // What couldn't be turned off is shown, and the end says to try zonk all-off.
        assert_eq!(result, Err(ProgramError::LeftOn.into()));
        assert!(lines[1].contains("block=light pin_failed"), "{lines:?}");
        let not_safe = format!(
            "{}\n  block=none {}",
            ZonkError::from(HardwareError::OutputNotSafe {
                socket: "D16".into()
            })
            .message(),
            HardwareError::OutputNotSafe {
                socket: "D16".into()
            }
        );
        assert_eq!(lines[2..], [not_safe, "Finished.".into()]);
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

    const ASK: &str = r#"{"type":"zonk_log","id":"log","inputs":{"TEXT":{"block":
        {"type":"zonk_ask","id":"ask","inputs":{"QUESTION":{"shadow":
        {"type":"zonk_text","id":"t","fields":{"TEXT":"Name?"}}}}}}}}"#;

    #[test]
    fn a_line_typed_in_the_terminal_answers_ask() {
        let board = MemoryBoard::new();
        let (sender, heard) = channel();
        sender.send(Heard::Line("Sam".into())).unwrap();
        let mut lines = Vec::new();
        let result = play(
            &started(ASK),
            1,
            Arc::new(board.clone()),
            &heard,
            &mut |line| {
                lines.push(line.to_owned());
                Ok(())
            },
        );
        assert_eq!(result, Ok(()));
        // The answer isn't shown again: the terminal shows what was typed.
        assert_eq!(
            lines,
            [
                "Running. Press Ctrl+C to stop.",
                "Name?",
                "  Sam",
                "Finished."
            ]
        );
    }

    #[test]
    fn a_question_nobody_is_left_to_answer_stops_the_project() {
        let board = MemoryBoard::new();
        let (sender, heard) = channel();
        drop(sender);
        let mut lines = Vec::new();
        let result = play(
            &started(ASK),
            1,
            Arc::new(board.clone()),
            &heard,
            &mut |line| {
                lines.push(line.to_owned());
                Ok(())
            },
        );
        assert_eq!(result, Ok(()));
        assert_eq!(
            lines,
            [
                "Running. Press Ctrl+C to stop.",
                "Name?",
                "Stopped, because nothing is left to answer."
            ]
        );
    }

    #[test]
    fn a_sensor_coming_back_is_said_in_the_editors_words() {
        let board = MemoryBoard::new();
        let lost = HardwareError::SensorNoEcho {
            socket: "D22".into(),
            misses: 3,
        };
        board.set_distance("D22", Err(lost));
        let text = started(
            r#"{"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
            {"type":"zonk_log","id":"log","inputs":{"TEXT":{"block":
            {"type":"mod:distance:distance","id":"d","fields":{"SOCKET":"D22","UNIT":"cm"}}}},
            "next":{"block":{"type":"zonk_wait","id":"wait","inputs":{"SECONDS":{"shadow":
            {"type":"zonk_number","id":"n","fields":{"NUM":0.01}}}}}}}}}}"#,
        );
        let (sender, heard) = channel();
        let mut lines = Vec::new();
        let result = play(&text, 1, Arc::new(board.clone()), &heard, &mut |line| {
            if line.starts_with("I can't hear the distance sensor on D22.") {
                board.set_distance("D22", Ok(Some(10.0)));
            }
            if line == "The distance sensor on D22 answers again." {
                sender.send(Heard::Stop).unwrap();
            }
            lines.push(line.to_owned());
            Ok(())
        });
        assert_eq!(result, Ok(()));
        assert!(
            lines.contains(&"The distance sensor on D22 answers again.".to_owned()),
            "{lines:?}"
        );
        assert_eq!(lines.last().map(String::as_str), Some("Stopped."));
    }

    /// "turn PWM on … percent of the time" blocks, one under another, each with this number.
    fn dimmed(percents: &[f64]) -> String {
        let mut blocks = String::new();
        for (index, percent) in percents.iter().enumerate().rev() {
            let next = if blocks.is_empty() {
                String::new()
            } else {
                format!(r#","next":{{"block":{blocks}}}"#)
            };
            blocks = format!(
                r#"{{"type":"mod:pwm_output:set","id":"dim{index}","fields":{{"SOCKET":"PWM"}},
                "inputs":{{"PERCENT":{{"shadow":{{"type":"zonk_number","id":"n{index}",
                "fields":{{"NUM":{percent}}}}}}}}}{next}}}"#
            );
        }
        blocks
    }

    #[test]
    fn the_pwm_socket_is_on_for_a_percentage_of_the_time() {
        let board = MemoryBoard::new();
        let text = started(&dimmed(&[0.0, 50.0, 100.0, 150.0, -5.0, 12.5, 0.0]));
        let (result, lines) = shown(&text, &board, false);
        assert_eq!(result, Ok(()));
        // A number past an end goes to that end, and the console says so.
        assert_eq!(
            lines,
            [
                "Running. Press Ctrl+C to stop.",
                "A socket can be on from 0 to 100 percent of the time, so it went to 100 \
                 instead of 150.",
                "A socket can be on from 0 to 100 percent of the time, so it went to 0 instead \
                 of -5.",
                "Finished.",
            ]
        );
        assert_eq!(
            board.told()[..7],
            [
                "PWM 0 percent",
                "PWM 50 percent",
                "PWM 100 percent",
                "PWM 100 percent",
                "PWM 0 percent",
                "PWM 12 percent",
                "PWM 0 percent",
            ]
        );
        assert!(board.taken().is_empty());
    }

    #[test]
    fn stop_turns_a_dimmed_light_off() {
        let board = MemoryBoard::new();
        let (result, lines) = shown(&started(&dimmed(&[50.0])), &board, true);
        assert_eq!(result, Ok(()));
        assert_eq!(lines.last().unwrap(), "Stopped.");
        assert_eq!(board.told(), ["PWM 50 percent", "PWM 0 percent"]);
        assert!(board.taken().is_empty());
    }

    #[test]
    fn a_dimmed_light_and_a_servo_cant_share_the_pwm_socket_in_one_project() {
        let board = MemoryBoard::new();
        let servo = r#"{"type":"mod:servo:turn","id":"turn","fields":{"SOCKET":"PWM"},
            "inputs":{"DEGREES":{"shadow":{"type":"zonk_number","id":"d",
            "fields":{"NUM":90}}}},"next":{"block":DIMMED}}"#;
        let text = started(&servo.replacen("DIMMED", &dimmed(&[50.0]), 1));
        let (result, lines) = shown(&text, &board, false);
        assert!(result.is_err(), "{lines:?}");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(board.told().is_empty(), "nothing started");
        assert!(board.taken().is_empty());
    }

    #[test]
    fn a_mistake_names_the_block_and_starts_nothing() {
        let board = MemoryBoard::new();
        let (result, lines) = shown(&started(r#"{"type":"zonk_wait","id":"w"}"#), &board, false);
        assert_eq!(result, Err(BlockError::EmptySlot.into()));
        assert_eq!(lines, ["  block=w empty_slot"]);
        assert!(board.told().is_empty());
    }
}
