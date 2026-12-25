//! Where Zonk's own notes go: what it logs for whoever looks after the Pi, apart from what a
//! project prints. Every command sets it up here, so none of them throws a warning away.

use std::io;

use tracing::{Level, Subscriber};
use tracing_subscriber::fmt::MakeWriter;

/// How much of what Zonk notes a command shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notes {
    /// Everything, as for a service whose notes go to the system's log.
    All,
    /// Only warnings and errors, as for a command someone runs to see what a project or a part
    /// does.
    Warnings,
}

/// Sends Zonk's notes to standard error from now on, so standard output has only what a command
/// prints. A second call changes nothing.
pub fn set_up(notes: Notes) {
    // It is already set up if this fails, and the first set-up stays.
    drop(tracing::subscriber::set_global_default(to(
        notes,
        io::stderr,
    )));
}

/// What writes these notes with this writer, a line each with no time and no colors: the
/// system's log adds its own time.
fn to<W>(notes: Notes, writer: W) -> impl Subscriber + Send + Sync
where
    W: for<'a> MakeWriter<'a> + Send + Sync + 'static,
{
    let most = match notes {
        Notes::All => Level::INFO,
        Notes::Warnings => Level::WARN,
    };
    tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_max_level(most)
        .with_writer(writer)
        .finish()
}

#[cfg(test)]
pub mod testing {
    use std::sync::{Arc, Mutex};

    use zonk_util::sync::lock;

    use super::*;

    /// What was noted, for a test to read.
    #[derive(Clone, Default)]
    pub struct Noted(Arc<Mutex<Vec<u8>>>);

    impl Noted {
        pub fn text(&self) -> String {
            String::from_utf8_lossy(&lock(&self.0)).into_owned()
        }
    }

    impl io::Write for Noted {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            lock(&self.0).extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Sends the notes of every thread of this test's process to what it returns, as
    /// [`set_up`] sends them to standard error.
    pub fn catch(notes: Notes) -> Noted {
        let noted = Noted::default();
        let writer = noted.clone();
        tracing::subscriber::set_global_default(to(notes, move || writer.clone()))
            .expect("one test in a process catches the notes");
        noted
    }
}

#[cfg(test)]
mod tests {
    use super::{testing::Noted, *};

    fn noted(notes: Notes) -> String {
        let kept = Noted::default();
        let writer = kept.clone();
        tracing::subscriber::with_default(to(notes, move || writer.clone()), || {
            tracing::debug!("how long it took");
            tracing::info!("the editor is ready");
            tracing::warn!(socket = "D5", "a sensor stopped answering");
            tracing::error!("an output may still be on");
        });
        kept.text()
    }

    #[test]
    fn a_service_notes_everything_but_the_details_for_debugging() {
        let text = noted(Notes::All);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].contains("INFO") && lines[0].ends_with("the editor is ready"));
        assert!(lines[1].contains("WARN") && lines[1].contains("socket=\"D5\""));
        assert!(lines[2].contains("ERROR"));
        assert!(!text.contains('\u{1b}'), "no colors: {text:?}");
    }

    #[test]
    fn a_command_someone_runs_notes_only_warnings_and_errors() {
        let text = noted(Notes::Warnings);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(lines[0].contains("a sensor stopped answering"));
        assert!(lines[1].contains("an output may still be on"));
    }

    #[test]
    fn setting_it_up_twice_keeps_the_first() {
        set_up(Notes::Warnings);
        set_up(Notes::All);
    }
}
