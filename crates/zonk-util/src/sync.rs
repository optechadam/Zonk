//! Locks that keep working after a thread crashed while holding one, and a way to hear of
//! changes without asking again and again.

use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(feature = "changes")]
use tokio::sync::watch;

/// Locks a mutex, even one that a crashed thread held. A crash in one project's thread or one
/// sensor's thread must not take the rest of Zonk with it, and what the mutex guards is always
/// whole between changes, so carrying on with it is safe.
pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits for the changes that a [`Changes`] counts.
#[cfg(feature = "changes")]
pub type Watch = watch::Receiver<u64>;

/// Counts changes to something, so that whoever shows it can wait for the next one instead of
/// looking again and again. It needs the `changes` feature, which brings tokio.
#[cfg(feature = "changes")]
#[derive(Debug)]
pub struct Changes(watch::Sender<u64>);

#[cfg(feature = "changes")]
impl Changes {
    /// No changes yet, and nobody waiting.
    #[must_use]
    pub fn new() -> Self {
        Self(watch::Sender::new(0))
    }

    /// Says that something changed. Everyone waiting hears of it.
    pub fn changed(&self) {
        self.0.send_modify(|count| *count = count.wrapping_add(1));
    }

    /// Whether anyone is waiting for the next change.
    #[must_use]
    pub fn is_watched(&self) -> bool {
        self.0.receiver_count() > 0
    }

    /// A way to wait for the next change. It hears of changes made after this call.
    #[must_use]
    pub fn watch(&self) -> Watch {
        self.0.subscribe()
    }
}

#[cfg(feature = "changes")]
impl Default for Changes {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, thread};

    use super::*;

    #[test]
    fn a_lock_held_by_a_thread_that_crashed_still_opens() {
        let shared = Arc::new(Mutex::new(1));
        let crashing = Arc::clone(&shared);
        let crashed = thread::spawn(move || {
            let mut number = crashing.lock().unwrap();
            *number = 2;
            panic!("crashed while holding the lock, for a test");
        })
        .join();
        assert!(crashed.is_err());
        assert!(shared.is_poisoned());
        *lock(&shared) += 1;
        assert_eq!(*lock(&shared), 3);
    }

    #[cfg(feature = "changes")]
    #[test]
    fn whoever_watches_hears_of_each_change_once() {
        let changes = Changes::default();
        changes.changed();
        let mut first = changes.watch();
        assert!(
            !first.has_changed().unwrap(),
            "a change from before watching"
        );
        changes.changed();
        let second = changes.watch();
        assert!(first.has_changed().unwrap());
        assert!(!second.has_changed().unwrap());
        first.mark_unchanged();
        changes.changed();
        changes.changed();
        assert!(first.has_changed().unwrap());
        assert!(second.has_changed().unwrap());
    }

    #[cfg(feature = "changes")]
    #[test]
    fn it_knows_whether_anyone_waits() {
        let changes = Changes::new();
        assert!(!changes.is_watched());
        let watching = changes.watch();
        assert!(changes.is_watched());
        drop(watching);
        assert!(!changes.is_watched());
    }

    #[cfg(feature = "changes")]
    #[tokio::test]
    async fn a_change_wakes_whoever_waits() {
        let changes = std::sync::Arc::new(Changes::new());
        let mut watching = changes.watch();
        let changing = std::sync::Arc::clone(&changes);
        let changer = thread::spawn(move || changing.changed());
        let woke = tokio::time::timeout(std::time::Duration::from_secs(5), watching.changed());
        assert!(woke.await.is_ok_and(|changed| changed.is_ok()));
        changer.join().unwrap();
    }
}
