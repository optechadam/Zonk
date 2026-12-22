//! Shows what happens in a run as lines in a terminal, for `zonk run`: the same words the editor
//! shows, from the same events.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

use zonk_errors::ZonkError;
use zonk_store::{Entry, EntryKind};

use crate::Event;

/// How often `watch` lets its caller look around while nothing happens.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// The line a terminal shows for a log entry, or `None` for one it doesn't show.
#[must_use]
pub fn terminal_line(entry: &Entry) -> Option<String> {
    match entry.kind {
        // Whoever started it says that it runs, and how to stop it.
        EntryKind::Started => None,
        EntryKind::Printed
        | EntryKind::LinesSkipped
        | EntryKind::SensorBack
        | EntryKind::Stopped
        | EntryKind::Finished => Some(entry.text.clone()),
        // Lines for the log are set in a little, apart from the project's own output.
        EntryKind::Wrote => Some(format!("  {}", entry.text)),
        // The block and the details, for whoever is looking for the cause.
        EntryKind::Problem | EntryKind::NotSafe => {
            let block = entry.block.as_deref().unwrap_or("none");
            let detail = entry.detail.as_deref().unwrap_or_default();
            Some(format!("{}\n  block={block} {detail}", entry.text))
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

/// Shows each event of one project as a line, until its run ends. `look` is called while
/// nothing happens, at least every tenth of a second, so the caller can stop the run. A run that
/// can't be heard any more counts as stopped.
pub fn watch(
    events: &Receiver<Event>,
    project: &str,
    show: &mut dyn FnMut(&str) -> Result<(), ZonkError>,
    look: &mut dyn FnMut(),
) -> Result<Watched, ZonkError> {
    let mut not_safe = false;
    loop {
        let event = match events.recv_timeout(LOOK_EVERY) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => {
                look();
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Ok(Watched {
                    finished: false,
                    not_safe,
                });
            }
        };
        if event.project != project {
            continue;
        }
        if let Some(line) = terminal_line(&event.entry) {
            show(&line)?;
        }
        match event.entry.kind {
            EntryKind::NotSafe => not_safe = true,
            EntryKind::Finished | EntryKind::Stopped => {
                return Ok(Watched {
                    finished: event.entry.kind == EntryKind::Finished,
                    not_safe,
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        sync::{Arc, mpsc::channel},
    };

    use zonk_board::{Board, MemoryBoard};
    use zonk_engine::fixtures::started;
    use zonk_modules::Modules;
    use zonk_store::Stamp;

    use super::*;
    use crate::{Request, Runner, StartedBy, StoppedBy};

    fn entry(kind: EntryKind, text: &str) -> Entry {
        Entry {
            seconds: 0.0,
            when: Stamp::default(),
            kind,
            text: text.into(),
            detail: None,
            block: None,
        }
    }

    #[test]
    fn each_kind_of_entry_has_its_line() {
        let line = |kind, text| terminal_line(&entry(kind, text));
        assert_eq!(line(EntryKind::Started, "Started with ZONK!"), None);
        for kind in [
            EntryKind::Printed,
            EntryKind::LinesSkipped,
            EntryKind::SensorBack,
            EntryKind::Stopped,
            EntryKind::Finished,
        ] {
            assert_eq!(line(kind, "words"), Some("words".into()), "{kind:?}");
        }
        assert_eq!(line(EntryKind::Wrote, "note"), Some("  note".into()));
        let problem = Entry {
            detail: Some("divided_by_zero".into()),
            block: Some("sum".into()),
            ..entry(EntryKind::Problem, "I can't divide by zero.")
        };
        assert_eq!(
            terminal_line(&problem).as_deref(),
            Some("I can't divide by zero.\n  block=sum divided_by_zero")
        );
        let stuck = entry(EntryKind::NotSafe, "The light may still be on.");
        assert_eq!(
            terminal_line(&stuck).as_deref(),
            Some("The light may still be on.\n  block=none ")
        );
    }

    fn runner(board: &MemoryBoard) -> (Runner, Receiver<Event>) {
        let sockets = board.sockets();
        let (sender, events) = channel();
        let modules = Modules::read(&[], &sockets);
        let board: Arc<dyn Board> = Arc::new(board.clone());
        (Runner::new(Ok(board), modules, &sockets, sender), events)
    }

    fn start(runner: &Runner, project: &str, workspace: &str) {
        runner
            .start(Request {
                project,
                name: "Project",
                workspace,
                by: StartedBy::Zonk,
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
        start(&runner, "other", &started(PRINT));
        start(&runner, "mine", &started(PRINT));
        let mut lines = Vec::new();
        let watched = watch(
            &events,
            "mine",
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
        start(&runner, "mine", &started(forever));
        let mut lines = Vec::new();
        let mut looked = 0;
        let watched = watch(
            &events,
            "mine",
            &mut |line| {
                lines.push(line.to_owned());
                Ok(())
            },
            &mut || {
                looked += 1;
                runner.stop_project("mine", StoppedBy::Stop).unwrap();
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

    #[test]
    fn a_line_that_cant_be_shown_ends_the_watch_and_nobody_left_counts_as_stopped() {
        let board = MemoryBoard::new();
        let (runner, events) = runner(&board);
        start(&runner, "mine", &started(PRINT));
        let broken = || {
            ZonkError::from(zonk_errors::Internal {
                detail: "closed".into(),
            })
        };
        let watched = watch(&events, "mine", &mut |_| Err(broken()), &mut || {});
        assert_eq!(watched, Err(broken()));
        drop(runner);
        let (sender, gone) = channel::<Event>();
        drop(sender);
        let watched = watch(&gone, "mine", &mut |_| Ok(()), &mut || {});
        assert_eq!(
            watched,
            Ok(Watched {
                finished: false,
                not_safe: false
            })
        );
    }
}
