//! Locks that keep working after a thread crashed while holding one.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks a mutex, even one that a crashed thread held. A crash in one project's thread or one
/// sensor's thread must not take the rest of Zonk with it, and what the mutex guards is always
/// whole between changes, so carrying on with it is safe.
pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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
}
