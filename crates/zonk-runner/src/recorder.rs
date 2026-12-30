//! Writes what happens to running projects into their logs, on a thread of its own so that a slow
//! SD card never holds up a project.

use std::{
    io,
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;
use zonk_store::{Entry, EntryKind, Stamp, Store};
use zonk_util::sync::lock;

use crate::{Event, EventKind, RunError};

/// Lines wait this long at most, to spare the SD card. Problems and endings are written at once.
const WRITE_EVERY: Duration = Duration::from_secs(5);

/// The thread that writes the logs.
#[derive(Debug)]
pub struct Recorder(thread::JoinHandle<()>);

impl Recorder {
    /// Whether it is still there to write the logs.
    #[must_use]
    pub fn is_well(&self) -> bool {
        !self.0.is_finished()
    }

    /// Waits until everything is written. Only ends once nothing can send events any more.
    pub fn finish(self) {
        if self.0.join().is_err() {
            tracing::error!("the log writer stopped early");
        }
    }
}

/// Whether the log writer has written a line that says an output may still be on, so that Zonk
/// can give it a moment before it ends. Each clone gives the same answer.
#[derive(Debug, Clone, Default)]
pub struct NotSafeLogged(Arc<(Mutex<bool>, Condvar)>);

impl NotSafeLogged {
    /// Waits, for `limit` at most, until such a line was written, or the card failed to take it.
    /// Returns whether it was.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> bool {
        let (logged, written) = &*self.0;
        let waited = written.wait_timeout_while(lock(logged), limit, |logged| !*logged);
        let (logged, _timed_out) = waited.unwrap_or_else(PoisonError::into_inner);
        *logged
    }

    fn mark(&self) {
        let (logged, written) = &*self.0;
        *lock(logged) = true;
        written.notify_all();
    }
}

/// Starts writing events to the logs. `logged` is marked once a line that says an output may
/// still be on has been written.
pub fn record(
    events: Receiver<Event>,
    store: Arc<Store>,
    logged: NotSafeLogged,
) -> Result<Recorder, ZonkError> {
    let thread = thread::Builder::new()
        .name("logs".into())
        .spawn(move || write_all(&events, &store, &logged));
    thread.map(Recorder).map_err(no_thread)
}

/// The error when the thread that writes the logs can't start. It has nothing to do with the SD
/// card, and as it happens while Zonk starts, no project was stopped.
fn no_thread(error: io::Error) -> ZonkError {
    let detail = format!("the thread that writes logs couldn't start: {error}");
    RunError::LogWriterBroke { detail }.into()
}

fn write_all(events: &Receiver<Event>, store: &Store, logged: &NotSafeLogged) {
    let mut write_at: Option<Instant> = None;
    loop {
        let event = write_at.map_or_else(
            || {
                events
                    .recv()
                    .map_err(|_gone| RecvTimeoutError::Disconnected)
            },
            |at| events.recv_timeout(at.saturating_duration_since(Instant::now())),
        );
        let (now, stuck) = match event {
            Ok(event) => {
                let stuck = event.kind == EventKind::NotSafe;
                let now = matches!(
                    event.kind,
                    EventKind::NotSafe
                        | EventKind::Problem
                        | EventKind::Stopped
                        | EventKind::Finished
                );
                // Only a saved project has a log: a tune being tried out, or a file run from a
                // terminal, has none.
                if let Some(project) = event.of.project().cloned()
                    && let Some(entry) = log_line(event)
                {
                    store.hold(&project, entry);
                }
                (now, stuck)
            }
            Err(RecvTimeoutError::Timeout) => (true, false),
            Err(RecvTimeoutError::Disconnected) => {
                write(store);
                return;
            }
        };
        if now {
            write(store);
            write_at = None;
        } else if write_at.is_none() {
            write_at = Instant::now().checked_add(WRITE_EVERY);
        }
        // It is written at once, above.
        if stuck {
            logged.mark();
        }
    }
}

/// The line an event becomes in its project's log, or `None` for one that is never kept. The
/// names of the kinds of line are what log files hold, so each event keeps the kind it has always
/// had.
fn log_line(event: Event) -> Option<Entry> {
    let kind = match event.kind {
        EventKind::Started => EntryKind::Started,
        EventKind::Stopped => EntryKind::Stopped,
        EventKind::Finished => EntryKind::Finished,
        EventKind::Problem => EntryKind::Problem,
        EventKind::NotSafe => EntryKind::NotSafe,
        EventKind::SensorBack => EntryKind::SensorBack,
        EventKind::Wrote => EntryKind::Wrote,
        EventKind::LinesSkipped => EntryKind::LinesSkipped,
        // What is printed is for whoever watches, never for the log.
        EventKind::Printed => return None,
        // Only a terminal shows it. The log says how the run ends, when it does.
        EventKind::KeepingOn => return None,
    };
    Some(Entry {
        seconds: event.seconds,
        when: Stamp::at(event.when),
        kind,
        text: event.text,
        detail: event.detail,
        block: event.block,
    })
}

fn write(store: &Store) {
    for (project, error) in store.save_held() {
        tracing::error!(%error, %project, "a log couldn't be written");
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::mpsc::channel,
        time::{SystemTime, UNIX_EPOCH},
    };

    use zonk_store::ProjectId;

    use super::*;
    use crate::RunOf;

    /// How long a test waits for the log thread before it gives up. Only a thread that hangs takes
    /// this long; a busy disk can take seconds to write a log.
    const PATIENCE: Duration = Duration::from_secs(60);

    fn event(of: &RunOf, kind: EventKind) -> Event {
        Event {
            of: of.clone(),
            seconds: 1.0,
            when: SystemTime::now(),
            kind,
            text: format!("{kind:?}"),
            detail: None,
            block: None,
        }
    }

    #[test]
    fn a_log_thread_that_can_t_start_is_its_own_error_and_not_blamed_on_the_sd_card() {
        let error = no_thread(io::Error::other("no memory"));
        assert_eq!(error.code(), "log_writer_broke");
        assert_eq!(
            error.to_string(),
            r#"log_writer_broke detail="the thread that writes logs couldn't start: no memory""#
        );
        assert_eq!(
            error.downcast_ref(),
            Some(&RunError::LogWriterBroke {
                detail: "the thread that writes logs couldn't start: no memory".into()
            })
        );
        // It happens as Zonk starts, before any project runs: none was stopped, and there is
        // no ZONK! to press.
        let words = error.message();
        for wrong in ["SD card", "stopped", "project", "ZONK!"] {
            assert!(!words.contains(wrong), "{wrong} in: {words}");
        }
        assert!(words.contains("couldn't start"), "{words}");
    }

    #[test]
    fn each_event_becomes_the_log_line_it_always_was_and_a_printed_line_none() {
        let when = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let kinds = [
            (EventKind::Started, "started"),
            (EventKind::Stopped, "stopped"),
            (EventKind::Finished, "finished"),
            (EventKind::Problem, "problem"),
            (EventKind::NotSafe, "not_safe"),
            (EventKind::SensorBack, "sensor_back"),
            (EventKind::Wrote, "wrote"),
            (EventKind::LinesSkipped, "lines_skipped"),
        ];
        for (kind, name) in kinds {
            let happened = Event {
                of: RunOf::Terminal,
                seconds: 2.5,
                when,
                kind,
                text: "I can't divide by zero.".into(),
                detail: Some("divided_by_zero".into()),
                block: Some("sum".into()),
            };
            let line = log_line(happened).unwrap();
            assert_eq!(line.kind.name(), name);
            assert_eq!(
                line,
                Entry {
                    seconds: 2.5,
                    when: Stamp::at(when),
                    kind: line.kind,
                    text: "I can't divide by zero.".into(),
                    detail: Some("divided_by_zero".into()),
                    block: Some("sum".into()),
                }
            );
            assert_eq!(line.when.time, 1_800_000_000);
        }
        // Without a detail or a block, the line has none either.
        let bare = log_line(event(&RunOf::Terminal, EventKind::Started)).unwrap();
        assert_eq!((bare.detail, bare.block), (None, None));
        assert_eq!(bare.text, "Started");
        assert_eq!(log_line(event(&RunOf::Terminal, EventKind::Printed)), None);
        assert_eq!(
            log_line(event(&RunOf::Terminal, EventKind::KeepingOn)),
            None
        );
    }

    #[test]
    fn problems_are_written_at_once_and_the_rest_by_the_end() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let id = store.create("Alarm", "{}").unwrap().id;
        let alarm = RunOf::Project(id.clone());
        let (sender, events) = channel();
        let logged = NotSafeLogged::default();
        let recorder = record(events, Arc::clone(&store), logged.clone());
        sender.send(event(&alarm, EventKind::Started)).unwrap();
        // Printed lines are only for whoever watches, so they never reach the log.
        sender.send(event(&alarm, EventKind::Printed)).unwrap();
        // Lines for a project that is gone, or for a tune being tried out, are dropped.
        let tune = RunOf::Tune("page".parse().unwrap());
        sender.send(event(&tune, EventKind::Wrote)).unwrap();
        let gone = RunOf::Project(ProjectId::random().unwrap());
        sender.send(event(&gone, EventKind::Wrote)).unwrap();
        // Nothing has said an output may be on, so whoever waits for it gives up.
        assert!(!logged.wait(Duration::from_millis(50)));
        sender.send(event(&alarm, EventKind::NotSafe)).unwrap();
        assert!(logged.wait(PATIENCE));
        // "Not safe" is written before it is marked, so the log has it already, with the line
        // held before it. That it is written at once is shown by this, not by how soon it came.
        // The same folder opened again has only what is on the card, not the lines held.
        let saved = || {
            let again = Store::open(folder.path()).unwrap();
            again.newest_lines(&id, 10).unwrap()
        };
        assert_eq!(saved().len(), 2);
        sender.send(event(&alarm, EventKind::Wrote)).unwrap();
        let recorder = recorder.unwrap();
        assert!(recorder.is_well());
        // It stays marked, for every clone.
        assert!(logged.clone().wait(Duration::ZERO));
        drop(sender);
        recorder.finish();
        let kinds: Vec<EntryKind> = saved().into_iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [EntryKind::Started, EntryKind::NotSafe, EntryKind::Wrote]
        );
    }

    #[test]
    fn only_a_project_s_events_go_in_a_log_and_a_tune_s_and_the_terminal_s_never_do() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let id = store.create("Alarm", "{}").unwrap().id;
        let (sender, events) = channel();
        let recorder = record(events, Arc::clone(&store), NotSafeLogged::default()).unwrap();
        // A page may have any name, even one that is a project's ID. Its tune is still a tune.
        let tunes = [
            RunOf::Tune("page".parse().unwrap()),
            RunOf::Tune(id.as_str().parse().unwrap()),
        ];
        let kinds = [EventKind::Started, EventKind::Wrote, EventKind::Stopped];
        for of in tunes.iter().chain([&RunOf::Terminal]) {
            for kind in kinds {
                sender.send(event(of, kind)).unwrap();
            }
        }
        for kind in kinds {
            sender
                .send(event(&RunOf::Project(id.clone()), kind))
                .unwrap();
        }
        drop(sender);
        recorder.finish();
        let again = Store::open(folder.path()).unwrap();
        let lines = again.newest_lines(&id, 10).unwrap();
        let kinds: Vec<EntryKind> = lines.into_iter().map(|line| line.kind).collect();
        assert_eq!(
            kinds,
            [EntryKind::Started, EntryKind::Wrote, EntryKind::Stopped]
        );
        // Nothing else was made for them on the card.
        let folders = std::fs::read_dir(folder.path().join("projects")).unwrap();
        let names: Vec<String> = folders
            .map(|found| found.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [id.as_str()]);
    }
}
