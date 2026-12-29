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
use zonk_store::{EntryKind, Store};
use zonk_util::sync::lock;

use crate::{Broke, Event, RunError};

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

/// The error when the thread that writes the logs can't start. It is a run's error, as when a
/// project's own thread can't start, because the SD card has nothing to do with it.
fn no_thread(error: io::Error) -> ZonkError {
    let why = Broke::NoLogThread(error.to_string());
    RunError::RunBroke { why }.into()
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
                let stuck = event.entry.kind == EntryKind::NotSafe;
                let now = matches!(
                    event.entry.kind,
                    EntryKind::NotSafe
                        | EntryKind::Problem
                        | EntryKind::Stopped
                        | EntryKind::Finished
                );
                // What is printed is for whoever watches, never for the log. A tune being tried
                // out isn't a project, so it has no log.
                if event.entry.kind != EntryKind::Printed
                    && let Ok(project) = event.project.parse()
                {
                    store.hold(&project, event.entry);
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

fn write(store: &Store) {
    for (project, error) in store.save_held() {
        tracing::error!(%error, %project, "a log couldn't be written");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use zonk_store::{Entry, ProjectId, Stamp};

    use super::*;

    /// How long a test waits for the log thread before it gives up. Only a thread that hangs takes
    /// this long; a busy disk can take seconds to write a log.
    const PATIENCE: Duration = Duration::from_secs(60);

    fn event(project: &str, kind: EntryKind) -> Event {
        Event {
            project: project.into(),
            entry: Entry {
                seconds: 1.0,
                when: Stamp::now(),
                kind,
                text: kind.name().into(),
                detail: None,
                block: None,
            },
        }
    }

    #[test]
    fn a_log_thread_that_can_t_start_is_not_blamed_on_the_sd_card() {
        let error = no_thread(io::Error::other("no memory"));
        assert_eq!(error.code(), "run_broke");
        assert_eq!(
            error.to_string(),
            "run_broke why=[the thread that writes logs couldn't start: no memory]"
        );
        assert!(!error.message().contains("SD card"), "{}", error.message());
    }

    #[test]
    fn problems_are_written_at_once_and_the_rest_by_the_end() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let id = store.create("Alarm", "{}").unwrap().id;
        let (sender, events) = channel();
        let logged = NotSafeLogged::default();
        let recorder = record(events, Arc::clone(&store), logged.clone());
        sender.send(event(id.as_str(), EntryKind::Started)).unwrap();
        // Printed lines are only for whoever watches, so they never reach the log.
        sender.send(event(id.as_str(), EntryKind::Printed)).unwrap();
        // Lines for a project that is gone, or for a tune being tried out, are dropped.
        sender.send(event("deleted", EntryKind::Wrote)).unwrap();
        sender.send(event("tune:page", EntryKind::Wrote)).unwrap();
        let gone = ProjectId::random().unwrap();
        sender.send(event(gone.as_str(), EntryKind::Wrote)).unwrap();
        // Nothing has said an output may be on, so whoever waits for it gives up.
        assert!(!logged.wait(Duration::from_millis(50)));
        sender.send(event(id.as_str(), EntryKind::NotSafe)).unwrap();
        assert!(logged.wait(PATIENCE));
        // "Not safe" is written before it is marked, so the log has it already, with the line
        // held before it. That it is written at once is shown by this, not by how soon it came.
        // The same folder opened again has only what is on the card, not the lines held.
        let saved = || {
            let again = Store::open(folder.path()).unwrap();
            again.newest_lines(&id, 10).unwrap()
        };
        assert_eq!(saved().len(), 2);
        sender.send(event(id.as_str(), EntryKind::Wrote)).unwrap();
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
}
