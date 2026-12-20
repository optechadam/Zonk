//! Notes in the log for failures that Zonk gets past without telling anyone on the page.

use std::fmt::Display;

/// Gives back the value, or notes the failure in the log and gives back nothing. For a failure
/// that Zonk can carry on from, but that someone troubleshooting later would want to know about.
/// `what` says what didn't happen, such as "the half-made project wasn't cleared away".
pub fn log_failure<T, E: Display>(result: Result<T, E>, what: &str) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            tracing::warn!(%error, "{what}");
            None
        }
    }
}

/// Runs `run` and gives back what it logged on this thread, one line for each note.
#[cfg(any(test, feature = "test-fixtures"))]
pub fn logged<R>(run: impl FnOnce() -> R) -> (R, String) {
    use std::{
        io,
        sync::{Arc, Mutex},
    };

    use crate::sync::lock;

    #[derive(Clone, Default)]
    struct Notes(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Notes {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            lock(&self.0).extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let notes = Notes::default();
    let writer = notes.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let result = tracing::subscriber::with_default(subscriber, run);
    let text = String::from_utf8_lossy(&lock(&notes.0)).into_owned();
    (result, text)
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    #[test]
    fn a_value_is_given_back_and_nothing_is_noted() {
        let (value, notes) = logged(|| log_failure(Ok::<_, io::Error>(4), "nothing went wrong"));
        assert_eq!(value, Some(4));
        assert_eq!(notes, "");
    }

    #[test]
    fn a_failure_is_noted_with_what_didnt_happen_and_why() {
        let failed: Result<u8, _> = Err(io::Error::other("the disk is full"));
        let (value, notes) = logged(|| log_failure(failed, "the copy wasn't kept"));
        assert_eq!(value, None);
        assert!(notes.contains("WARN"), "{notes}");
        assert!(notes.contains("the copy wasn't kept"), "{notes}");
        assert!(notes.contains("error=the disk is full"), "{notes}");
        assert_eq!(notes.lines().count(), 1, "{notes}");
    }

    #[test]
    fn notes_from_another_thread_are_not_caught() {
        let ((), notes) = logged(|| {
            std::thread::spawn(|| tracing::warn!("somewhere else"))
                .join()
                .unwrap_or_default();
        });
        assert_eq!(notes, "");
    }
}
