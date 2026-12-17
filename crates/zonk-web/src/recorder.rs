//! Writes what happens to running projects into their logs, on a thread of its own so that a slow
//! SD card never holds up a project.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use zonk_errors::ZonkError;
use zonk_runner::{Event, EventKind};
use zonk_store::{Entry, Stamp, Store};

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
        .map_err(|error| ZonkError::StorageFailed {
            detail: error.to_string(),
        })
}

fn write_all(events: &Receiver<Event>, store: &Store, not_safe: &dyn Fn()) {
    let mut waiting: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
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
                let project = event.project.clone();
                waiting.entry(project).or_default().push(entry(event));
                (now, stuck)
            }
            Err(RecvTimeoutError::Timeout) => (true, false),
            Err(RecvTimeoutError::Disconnected) => {
                write(&mut waiting, store);
                return;
            }
        };
        if now {
            write(&mut waiting, store);
            write_at = None;
        } else if write_at.is_none() {
            write_at = Instant::now().checked_add(WRITE_EVERY);
        }
        if stuck {
            not_safe();
        }
    }
}

fn write(waiting: &mut BTreeMap<String, Vec<Entry>>, store: &Store) {
    for (project, entries) in std::mem::take(waiting) {
        match store.log(&project).and_then(|log| log.add(&entries)) {
            // A deleted project, or a tune being tried out, has no log.
            Ok(()) | Err(ZonkError::ProjectMissing) => {}
            Err(error) => tracing::error!(%error, project, "a log couldn't be written"),
        }
    }
}

fn entry(event: Event) -> Entry {
    Entry {
        seconds: event.seconds,
        when: Stamp::now(),
        kind: event.kind.name().into(),
        text: event.text,
        detail: event.detail,
        block: event.block,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use super::*;

    fn event(project: &str, kind: EventKind) -> Event {
        Event {
            project: project.into(),
            seconds: 1.0,
            kind,
            text: kind.name().into(),
            detail: None,
            block: None,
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
        sender.send(event(&id, EventKind::Started)).unwrap();
        sender.send(event("deleted", EventKind::Wrote)).unwrap();
        sender.send(event(&id, EventKind::NotSafe)).unwrap();
        was_stuck.recv_timeout(Duration::from_secs(5)).unwrap();
        let log = store.log(&id).unwrap();
        assert_eq!(log.newest(10).unwrap().len(), 2);
        sender.send(event(&id, EventKind::Wrote)).unwrap();
        let recorder = recorder.unwrap();
        assert!(recorder.is_well());
        drop(sender);
        recorder.finish();
        let kinds: Vec<String> = log
            .newest(10)
            .unwrap()
            .into_iter()
            .map(|e| e.kind)
            .collect();
        assert_eq!(kinds, ["started", "not_safe", "wrote"]);
    }
}
