//! Writes what happens to running projects into their logs, on a thread of its own so that a slow
//! SD card never holds up a project.

use std::{
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;
use zonk_store::{EntryKind, Store, StoreError};

use crate::Event;

/// Lines wait this long at most, to spare the SD card. Problems and endings are written at once.
const WRITE_EVERY: Duration = Duration::from_secs(5);

/// The thread that writes the logs.
#[derive(Debug)]
pub struct Recorder(thread::JoinHandle<()>);

impl Recorder {
    /// Whether it is still there to notice an output that stays on.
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

/// Starts writing events to the logs. `not_safe` is called when an output may be stuck on.
pub fn record(
    events: Receiver<Event>,
    store: Arc<Store>,
    not_safe: impl Fn() + Send + 'static,
) -> Result<Recorder, ZonkError> {
    let thread = thread::Builder::new()
        .name("logs".into())
        .spawn(move || write_all(&events, &store, &not_safe));
    thread
        .map(Recorder)
        .map_err(|error| StoreError::failed("the thread that writes logs", error).into())
}

fn write_all(events: &Receiver<Event>, store: &Store, not_safe: &dyn Fn()) {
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
        if stuck {
            not_safe();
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
    fn problems_are_written_at_once_and_the_rest_by_the_end() {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(folder.path()).unwrap());
        let id = store.create("Alarm", "{}").unwrap().id;
        let (sender, events) = channel();
        let (stuck, was_stuck) = channel();
        let recorder = record(events, Arc::clone(&store), move || stuck.send(()).unwrap());
        sender.send(event(id.as_str(), EntryKind::Started)).unwrap();
        // Printed lines are only for whoever watches, so they never reach the log.
        sender.send(event(id.as_str(), EntryKind::Printed)).unwrap();
        // Lines for a project that is gone, or for a tune being tried out, are dropped.
        sender.send(event("deleted", EntryKind::Wrote)).unwrap();
        sender.send(event("tune:page", EntryKind::Wrote)).unwrap();
        let gone = ProjectId::random().unwrap();
        sender.send(event(gone.as_str(), EntryKind::Wrote)).unwrap();
        sender.send(event(id.as_str(), EntryKind::NotSafe)).unwrap();
        was_stuck.recv_timeout(PATIENCE).unwrap();
        // "Not safe" is written before Zonk is told, so the log has it already, with the line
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
        drop(sender);
        recorder.finish();
        let kinds: Vec<EntryKind> = saved().into_iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [EntryKind::Started, EntryKind::NotSafe, EntryKind::Wrote]
        );
    }
}
