//! Shows what happens in a run as lines in a terminal, for `zonk run`: the same words the editor
//! shows, from the same events.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;

use crate::{Event, EventKind, RunOf};

/// How often `watch` lets its caller look around while nothing happens.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The line a terminal shows for an event, or `None` for one it doesn't show.
#[must_use]
pub fn terminal_line(event: &Event) -> Option<String> {
    match event.kind {
        // Whoever started it says that it runs, and how to stop it.
        EventKind::Started => None,
        EventKind::Printed
        | EventKind::LinesSkipped
        | EventKind::SensorBack
        | EventKind::KeepingOn
        | EventKind::Stopped
        | EventKind::Finished => Some(event.text.clone()),
        // Lines for the log are set in a little, apart from the project's own output.
        EventKind::Wrote => Some(format!("  {}", event.text)),
        // The block and the details, for whoever is looking for the cause.
        EventKind::Problem | EventKind::NotSafe => {
            let block = event.block.as_deref().unwrap_or("none");
            let detail = event.detail.as_deref().unwrap_or_default();
            Some(format!("{}\n  block={block} {detail}", event.text))
        }
    }
}

/// How a watched run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watched {
    /// It had nothing left to do, rather than being stopped.
    pub finished: bool,
    /// An output may still be on.
    pub not_safe: bool,
}

/// Shows each event of one project as a line, until its run ends. `look` is called at least every
/// tenth of a second, even while lines keep coming, so the caller can stop the run. A run that
/// can't be heard any more counts as stopped.
pub fn watch(
    events: &Receiver<Event>,
    of: &RunOf,
    show: &mut dyn FnMut(&str) -> Result<(), ZonkError>,
    look: &mut dyn FnMut(),
) -> Result<Watched, ZonkError> {
    let mut not_safe = false;
    let mut looked = Instant::now();
    loop {
        if looked.elapsed() >= LOOK_EVERY {
            look();
            looked = Instant::now();
        }
        let event = match events.recv_timeout(LOOK_EVERY) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                return Ok(Watched {
                    finished: false,
                    not_safe,
                });
            }
        };
        if event.of != *of {
            continue;
        }
        if let Some(line) = terminal_line(&event) {
            show(&line)?;
        }
        match event.kind {
            EventKind::NotSafe => not_safe = true,
            EventKind::Finished | EventKind::Stopped => {
                return Ok(Watched {
                    finished: event.kind == EventKind::Finished,
                    not_safe,
                });
            }
            // These are only lines to show. Each kind is named, so a new one must be placed.
            EventKind::Started
            | EventKind::Problem
            | EventKind::SensorBack
            | EventKind::Wrote
            | EventKind::LinesSkipped
            | EventKind::KeepingOn
            | EventKind::Printed => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        collections::BTreeSet,
        sync::{Arc, mpsc::channel},
        time::SystemTime,
    };

    use zonk_board::{Board, MemoryBoard};
    use zonk_engine::fixtures::started;
    use zonk_errors::words;
    use zonk_modules::Modules;

    use super::*;
    use crate::{Caller, Request, Runner, StartedBy, StoppedBy};

    fn event(kind: EventKind, text: &str) -> Event {
        Event {
            of: RunOf::Terminal,
            seconds: 0.0,
            when: SystemTime::UNIX_EPOCH,
            kind,
            text: text.into(),
            detail: None,
            block: None,
        }
    }

    #[test]
    fn each_kind_of_event_has_its_line() {
        let line = |kind, text| terminal_line(&event(kind, text));
        assert_eq!(line(EventKind::Started, "Started with ZONK!"), None);
        for kind in [
            EventKind::Printed,
            EventKind::LinesSkipped,
            EventKind::SensorBack,
            EventKind::KeepingOn,
            EventKind::Stopped,
            EventKind::Finished,
        ] {
            assert_eq!(line(kind, "words"), Some("words".into()), "{kind:?}");
        }
        assert_eq!(line(EventKind::Wrote, "note"), Some("  note".into()));
        let problem = Event {
            detail: Some("divided_by_zero".into()),
            block: Some("sum".into()),
            ..event(EventKind::Problem, "I can't divide by zero.")
        };
        assert_eq!(
            terminal_line(&problem).as_deref(),
            Some("I can't divide by zero.\n  block=sum divided_by_zero")
        );
        let stuck = event(EventKind::NotSafe, "The light may still be on.");
        assert_eq!(
            terminal_line(&stuck).as_deref(),
            Some("The light may still be on.\n  block=none ")
        );
    }

    fn runner(board: &MemoryBoard) -> (Runner, Receiver<Event>) {
        let sockets = board.sockets();
        let modules = Modules::read(&[], &sockets);
        let board: Arc<dyn Board> = Arc::new(board.clone());
        let runner = Runner::new(Ok(board), modules, &sockets, || {});
        let events = runner.listen();
        (runner, events)
    }

    fn start(runner: &Runner, of: &RunOf, workspace: &str) {
        runner
            .start(Request {
                of,
                name: "Project",
                workspace,
                by: StartedBy::Zonk,
                caller: &Caller::Terminal,
                seed: 1,
                breakpoints: &BTreeSet::new(),
                slow: None,
            })
            .unwrap();
    }

    const PRINT: &str = r#"{"type":"zonk_print","id":"print","inputs":{"TEXT":{"shadow":
        {"type":"zonk_text","id":"t","fields":{"TEXT":"hello Zonk"}}}},"next":{"block":
        {"type":"zonk_log","id":"log","inputs":{"TEXT":{"shadow":
        {"type":"zonk_text","id":"n","fields":{"TEXT":"a note"}}}},"next":{"block":
        {"type":"zonk_print","id":"sum","inputs":{"TEXT":{"block":
        {"type":"zonk_math","id":"divide","fields":{"OP":"divide"},"inputs":{
        "A":{"shadow":{"type":"zonk_number","id":"a","fields":{"NUM":1}}},
        "B":{"shadow":{"type":"zonk_number","id":"b","fields":{"NUM":0}}}}}}}}}}}}"#;

    #[test]
    fn a_run_is_shown_line_by_line_until_it_ends() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        // Another project's lines aren't shown.
        start(
            &runner,
            &RunOf::Tune("other".parse().unwrap()),
            &started(PRINT),
        );
        start(&runner, &RunOf::Terminal, &started(PRINT));
        let mut lines = Vec::new();
        let watched = watch(
            &events,
            &RunOf::Terminal,
            &mut |line| {
                lines.push(line.to_owned());
                Ok(())
            },
            &mut || {},
        );
        assert_eq!(
            watched,
            Ok(Watched {
                finished: true,
                not_safe: false
            })
        );
        assert_eq!(
            lines,
            [
                "hello Zonk",
                "  a note",
                "I can't divide by zero. Check the number after the ÷.\n  block=divide divided_by_zero",
                "Finished.",
            ]
        );
    }

    #[test]
    fn looking_around_can_stop_the_run() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        let forever = r#"{"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
            {"type":"zonk_wait","id":"wait","inputs":{"SECONDS":{"shadow":
            {"type":"zonk_number","id":"n","fields":{"NUM":1}}}}}}}}"#;
        start(&runner, &RunOf::Terminal, &started(forever));
        let mut lines = Vec::new();
        let mut looked = 0;
        let watched = watch(
            &events,
            &RunOf::Terminal,
            &mut |line| {
                lines.push(line.to_owned());
                Ok(())
            },
            &mut || {
                looked += 1;
                runner
                    .stop_project(&RunOf::Terminal, StoppedBy::Stop, &Caller::Terminal)
                    .unwrap();
            },
        );
        assert_eq!(
            watched,
            Ok(Watched {
                finished: false,
                not_safe: false
            })
        );
        assert!(looked >= 1);
        assert_eq!(lines, ["Stopped."]);
    }

    /// Watches a project, stopping it the first time it looks around.
    fn stopped_at_once(runner: &Runner, events: &Receiver<Event>) -> (Watched, Vec<String>) {
        let mut lines = Vec::new();
        let watched = watch(
            events,
            &RunOf::Terminal,
            &mut |line| {
                lines.push(line.to_owned());
                Ok(())
            },
            &mut || {
                runner
                    .stop_project(&RunOf::Terminal, StoppedBy::Stop, &Caller::Terminal)
                    .unwrap()
            },
        );
        (watched.unwrap(), lines)
    }

    #[test]
    fn a_run_that_prints_without_a_pause_can_still_be_stopped() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        let chatty = r#"{"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
            {"type":"zonk_print","id":"print","inputs":{"TEXT":{"shadow":
            {"type":"zonk_text","id":"t","fields":{"TEXT":"again"}}}}}}}}"#;
        start(&runner, &RunOf::Terminal, &started(chatty));
        let (watched, lines) = stopped_at_once(&runner, &events);
        assert!(!watched.finished);
        assert_eq!(lines.first().map(String::as_str), Some("again"));
        assert_eq!(lines.last().map(String::as_str), Some("Stopped."));
    }

    #[test]
    fn a_light_that_wont_turn_off_is_said_before_the_run_ends() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        let light = r#"{"type":"mod:led_button:set_light","id":"light",
            "fields":{"SOCKET":"D16","STATE":"on"},"next":{"block":
            {"type":"zonk_forever","id":"loop","inputs":{"DO":{"block":
            {"type":"zonk_wait","id":"wait","inputs":{"SECONDS":{"shadow":
            {"type":"zonk_number","id":"n","fields":{"NUM":1}}}}}}}}}}"#;
        start(&runner, &RunOf::Terminal, &started(light));
        while board.told().is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
        board.break_socket("D16");
        let (watched, lines) = stopped_at_once(&runner, &events);
        assert_eq!(
            watched,
            Watched {
                finished: false,
                not_safe: true
            }
        );
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].starts_with("I couldn't turn off D16."),
            "{lines:?}"
        );
        assert!(lines[0].contains("block=none output_not_safe"), "{lines:?}");
        assert_eq!(lines[1], "Stopped.");
    }

    /// Watches a project, stopping it once it has looked around this many times after saying that
    /// something is still on, or after two seconds if it never says so.
    fn stopped_after_still_on(
        runner: &Runner,
        events: &Receiver<Event>,
        looks: u32,
    ) -> (Watched, Vec<String>) {
        let said = Cell::new(false);
        let mut looked_since = 0;
        let began = Instant::now();
        let mut lines = Vec::new();
        let watched = watch(
            events,
            &RunOf::Terminal,
            &mut |line| {
                said.set(said.get() || line == words::STILL_ON_IN_THE_TERMINAL);
                lines.push(line.to_owned());
                Ok(())
            },
            &mut || {
                if said.get() {
                    looked_since += 1;
                }
                if looked_since > looks || began.elapsed() > Duration::from_secs(2) {
                    runner
                        .stop_project(&RunOf::Terminal, StoppedBy::Stop, &Caller::Terminal)
                        .unwrap();
                }
            },
        );
        (watched.unwrap(), lines)
    }

    #[test]
    fn blocks_that_end_with_a_light_on_say_so_once_and_ctrl_c_still_stops_them() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        let light = r#"{"type":"mod:led_button:set_light","id":"light",
            "fields":{"SOCKET":"D16","STATE":"on"}}"#;
        start(&runner, &RunOf::Terminal, &started(light));
        // It looks around a few times after the line, so a line said on every look would show.
        let (watched, lines) = stopped_after_still_on(&runner, &events, 3);
        assert_eq!(
            watched,
            Watched {
                finished: false,
                not_safe: false
            }
        );
        assert_eq!(lines, [words::STILL_ON_IN_THE_TERMINAL, "Stopped."]);
        assert_eq!(board.told(), ["D16 on", "D16 off"]);
    }

    #[test]
    fn blocks_that_end_with_nothing_on_never_say_something_is_still_on() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        let on_and_off = r#"{"type":"mod:led_button:set_light","id":"on",
            "fields":{"SOCKET":"D16","STATE":"on"},"next":{"block":
            {"type":"mod:led_button:set_light","id":"off",
            "fields":{"SOCKET":"D16","STATE":"off"}}}}"#;
        start(&runner, &RunOf::Terminal, &started(on_and_off));
        let (watched, lines) = stopped_after_still_on(&runner, &events, 3);
        assert_eq!(
            watched,
            Watched {
                finished: true,
                not_safe: false
            }
        );
        assert_eq!(lines, ["Finished."]);
    }

    #[test]
    fn only_the_end_of_a_run_ends_the_watch_whatever_kinds_of_line_come_first() {
        let (sender, events) = channel::<Event>();
        let kinds = [
            (EventKind::Started, "started"),
            (EventKind::Problem, "problem"),
            (EventKind::SensorBack, "sensor_back"),
            (EventKind::Wrote, "wrote"),
            (EventKind::LinesSkipped, "lines_skipped"),
            (EventKind::Printed, "printed"),
            (EventKind::KeepingOn, "keeping_on"),
            (EventKind::Finished, "finished"),
            // The watch has ended by now, so this one is never shown.
            (EventKind::Printed, "printed"),
        ];
        for (kind, text) in kinds {
            sender.send(event(kind, text)).unwrap();
        }
        let mut lines = Vec::new();
        let mut show = |line: &str| {
            lines.push(
                line.split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            );
            Ok(())
        };
        let watched = watch(&events, &RunOf::Terminal, &mut show, &mut || {}).unwrap();
        assert_eq!(
            watched,
            Watched {
                finished: true,
                not_safe: false
            }
        );
        let shown = [
            "problem",
            "sensor_back",
            "wrote",
            "lines_skipped",
            "printed",
            "keeping_on",
            "finished",
        ];
        assert_eq!(lines, shown);
    }

    #[test]
    fn a_line_that_cant_be_shown_ends_the_watch_and_nobody_left_counts_as_stopped() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        start(&runner, &RunOf::Terminal, &started(PRINT));
        let broken = || {
            ZonkError::from(zonk_errors::Internal {
                detail: "closed".into(),
            })
        };
        let watched = watch(
            &events,
            &RunOf::Terminal,
            &mut |_| Err(broken()),
            &mut || {},
        );
        assert_eq!(watched, Err(broken()));
        drop(runner);
        let (sender, gone) = channel::<Event>();
        drop(sender);
        let watched = watch(&gone, &RunOf::Terminal, &mut |_| Ok(()), &mut || {});
        assert_eq!(
            watched,
            Ok(Watched {
                finished: false,
                not_safe: false
            })
        );
    }
}
