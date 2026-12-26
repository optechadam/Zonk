//! The person at the Pi: what they are told, what they are asked and what they answer. The
//! words go through any reader and writer, so tests can type the answers.

use std::{
    io::{BufRead, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use zonk_errors::{CommandError, ZonkError};

use crate::{check::Check, words};

/// What a person said they saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// What the question asks did happen.
    Yes,
    /// It didn't.
    No,
    /// They didn't say.
    Skipped,
}

/// Whoever is at the Pi.
pub trait Person {
    /// Says which check is next and what it needs plugged in. For a check that asks something
    /// of a person, also says what to do and waits until they are ready. False if they would
    /// sooner skip it.
    ///
    /// # Errors
    ///
    /// If the person can't be told.
    fn ready(&mut self, check: &Check) -> Result<bool, ZonkError>;

    /// Says that the check's project has started, so this is the time to watch the part.
    ///
    /// # Errors
    ///
    /// If the person can't be told.
    fn started(&mut self) -> Result<(), ZonkError>;

    /// Asks what happened.
    ///
    /// # Errors
    ///
    /// If the person can't be asked.
    fn ask(&mut self, question: &str) -> Result<Answer, ZonkError>;
}

/// A person at a terminal. `typed` gives each line they type, without its end, and `None` once
/// they can type no more.
pub struct Terminal<T, W> {
    typed: T,
    out: W,
}

impl<T: FnMut() -> Option<String>, W: Write> Terminal<T, W> {
    /// A terminal that reads what is typed from `typed` and writes to `out`.
    pub const fn new(typed: T, out: W) -> Self {
        Self { typed, out }
    }

    fn say(&mut self, text: &str) -> Result<(), ZonkError> {
        say(&mut self.out, text)
    }

    /// Asks until one of the answers is typed. Nothing left to read counts as skipping.
    fn until<A: Copy>(
        &mut self,
        hint: &str,
        again: &str,
        read: impl Fn(&str) -> Option<A>,
        skipped: A,
    ) -> Result<A, ZonkError> {
        self.say(hint)?;
        loop {
            let Some(line) = (self.typed)() else {
                return Ok(skipped);
            };
            if let Some(answer) = read(line.trim().to_lowercase().as_str()) {
                return Ok(answer);
            }
            self.say(again)?;
        }
    }
}

/// Writes a line.
///
/// # Errors
///
/// [`CommandError::PrintFailed`] if it can't be written.
pub fn say(out: &mut impl Write, text: &str) -> Result<(), ZonkError> {
    let written = writeln!(out, "{text}").and_then(|()| out.flush());
    written.map_err(|error| {
        CommandError::PrintFailed {
            detail: error.to_string(),
        }
        .into()
    })
}

impl<T: FnMut() -> Option<String>, W: Write> Person for Terminal<T, W> {
    fn ready(&mut self, check: &Check) -> Result<bool, ZonkError> {
        self.say("")?;
        self.say(&words::check_starts(&check.name))?;
        for part in &check.parts {
            self.say(&words::plug_in(&part.part, &part.socket))?;
        }
        let Some(person) = &check.person else {
            return Ok(true);
        };
        if let Some(to_do) = &person.to_do {
            self.say(to_do)?;
        }
        let read = |typed: &str| match typed {
            "" | "y" | "yes" => Some(true),
            "s" | "skip" => Some(false),
            _ => None,
        };
        self.until(words::READY, words::READY_AGAIN, read, false)
    }

    fn started(&mut self) -> Result<(), ZonkError> {
        self.say(words::RUNNING_NOW)
    }

    fn ask(&mut self, question: &str) -> Result<Answer, ZonkError> {
        self.say(question)?;
        let read = |typed: &str| match typed {
            "y" | "yes" => Some(Answer::Yes),
            "n" | "no" => Some(Answer::No),
            "s" | "skip" => Some(Answer::Skipped),
            _ => None,
        };
        self.until(
            words::HOW_TO_ANSWER,
            words::ANSWER_AGAIN,
            read,
            Answer::Skipped,
        )
    }
}

/// How often waiting for a typed line looks at whether to stop.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// Gives each line typed into `input`, and `None` once it has ended or `stop` is set. Waiting
/// for a line ends as soon as `stop` is set, which reading the terminal directly wouldn't: so
/// Ctrl+C at a question still leaves time to clean up. The reading has a thread of its own,
/// which starts with the first line asked for, so a class code typed before then isn't taken
/// for an answer.
pub fn typed_lines(
    input: impl BufRead + Send + 'static,
    stop: Arc<AtomicBool>,
) -> impl FnMut() -> Option<String> {
    let (send, lines) = mpsc::channel();
    let mut not_started = Some((input, send));
    move || {
        if let Some((input, send)) = not_started.take() {
            thread::spawn(move || {
                for line in input.lines() {
                    // An unreadable line, or nobody left to give it to, ends the typing.
                    let Ok(line) = line else { return };
                    if send.send(line).is_err() {
                        return;
                    }
                }
            });
        }
        loop {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            match lines.recv_timeout(LOOK_EVERY) {
                Ok(line) => return Some(line),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::VecDeque;

    /// Gives these lines as if they were typed, then nothing more.
    pub(crate) fn typing(lines: &[&str]) -> impl FnMut() -> Option<String> + use<> {
        let mut lines: VecDeque<String> = lines.iter().map(|line| (*line).to_owned()).collect();
        move || lines.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Cursor, Read};

    use super::{testing::typing, *};
    use crate::check::{Expect, Part, Person as Asked};

    fn check(person: Option<Asked>) -> Check {
        Check {
            folder: "checks/led".into(),
            name: "LED blinks".into(),
            limit: Duration::from_secs(1),
            parts: vec![Part {
                part: "LED".into(),
                socket: "D16".into(),
            }],
            person,
            expect: Expect::default(),
            workspace: serde_json::from_str("{}").unwrap(),
        }
    }

    fn asked() -> Option<Asked> {
        Some(Asked {
            to_do: Some("Watch the LED.".into()),
            question: "Did the light blink three times?".into(),
        })
    }

    /// Whether the person was ready for a check, with these lines typed, and what they read.
    fn ready(check: &Check, typed: &[&str]) -> (bool, String) {
        let mut out = Vec::new();
        let ready = Terminal::new(typing(typed), &mut out).ready(check);
        (ready.unwrap(), String::from_utf8(out).unwrap())
    }

    /// The answer to a question with these lines typed, and what the person read.
    fn answer(typed: &[&str]) -> (Answer, String) {
        let mut out = Vec::new();
        let answer = Terminal::new(typing(typed), &mut out).ask("Did it blink?");
        (answer.unwrap(), String::from_utf8(out).unwrap())
    }

    #[test]
    fn a_check_without_a_person_is_only_announced() {
        let (ready, read) = ready(&check(None), &[]);
        assert!(ready);
        assert_eq!(read, "\nCheck: LED blinks\nPlug in: LED in D16\n");
    }

    #[test]
    fn a_check_with_a_person_waits_until_they_are_ready() {
        let (went, read) = ready(&check(asked()), &[""]);
        assert!(went);
        assert_eq!(
            read,
            "\nCheck: LED blinks\nPlug in: LED in D16\nWatch the LED.\n\
             Press Enter to start, or type skip.\n"
        );
        assert!(ready(&check(asked()), &["Yes"]).0);
        assert!(ready(&check(asked()), &[" y "]).0);
        assert!(!ready(&check(asked()), &["skip"]).0);
        assert!(!ready(&check(asked()), &["S"]).0);
        // Nobody there to press Enter.
        assert!(!ready(&check(asked()), &[]).0);
        let (went, read) = ready(&check(asked()), &["what?", "no", ""]);
        assert!(went);
        assert_eq!(
            read.matches("I didn't get that. Press Enter to start, or type skip.\n")
                .count(),
            2
        );
        let silent = Some(Asked {
            to_do: None,
            question: "Lit?".into(),
        });
        let (_, read) = ready(&check(silent), &[""]);
        assert_eq!(
            read,
            "\nCheck: LED blinks\nPlug in: LED in D16\nPress Enter to start, or type skip.\n"
        );
    }

    #[test]
    fn the_person_is_told_when_the_project_starts() {
        let mut out = Vec::new();
        Terminal::new(typing(&[]), &mut out).started().unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "It is running now.\n");
    }

    #[test]
    fn yes_no_and_skip_are_answers_and_anything_else_is_asked_again() {
        let (said, read) = answer(&["yes"]);
        assert_eq!(said, Answer::Yes);
        assert_eq!(read, "Did it blink?\nType yes, no or skip.\n");
        for (typed, wanted) in [
            ("y", Answer::Yes),
            ("YES", Answer::Yes),
            ("no", Answer::No),
            (" N ", Answer::No),
            ("skip", Answer::Skipped),
            ("s", Answer::Skipped),
        ] {
            assert_eq!(answer(&[typed]).0, wanted, "{typed}");
        }
        let (said, read) = answer(&["maybe", "", "no"]);
        assert_eq!(said, Answer::No);
        assert_eq!(
            read,
            "Did it blink?\nType yes, no or skip.\n\
             I didn't get that. Type yes, no or skip.\n\
             I didn't get that. Type yes, no or skip.\n"
        );
        // Nothing more to read, as when the answers are piped in and run out.
        assert_eq!(answer(&[]).0, Answer::Skipped);
        assert_eq!(answer(&["perhaps"]).0, Answer::Skipped);
    }

    /// Something that can't be written to.
    struct Closed;

    impl Write for Closed {
        fn write(&mut self, _bytes: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("closed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_terminal_that_cant_be_written_to_is_an_error() {
        let mut terminal = Terminal::new(typing(&["yes"]), Closed);
        let error = terminal.ask("Did it blink?").unwrap_err();
        assert_eq!(error.code(), "print_failed");
        assert_eq!(
            terminal.ready(&check(asked())).unwrap_err().code(),
            "print_failed"
        );
        assert_eq!(terminal.started().unwrap_err().code(), "print_failed");
    }

    /// Typing that never ends and never says anything, like a terminal nobody is at.
    struct Silent;

    impl Read for Silent {
        fn read(&mut self, _bytes: &mut [u8]) -> io::Result<usize> {
            thread::sleep(Duration::from_secs(3_600));
            Ok(0)
        }
    }

    #[test]
    fn typed_lines_come_one_at_a_time_until_they_end() {
        let stop = Arc::new(AtomicBool::new(false));
        let mut typed = typed_lines(Cursor::new("yes\nno\r\nlast"), stop);
        assert_eq!(typed().as_deref(), Some("yes"));
        assert_eq!(typed().as_deref(), Some("no"));
        assert_eq!(typed().as_deref(), Some("last"));
        assert_eq!(typed(), None);
        assert_eq!(typed(), None);
    }

    #[test]
    fn waiting_for_a_line_ends_when_told_to_stop() {
        let stop = Arc::new(AtomicBool::new(false));
        let mut typed = typed_lines(io::BufReader::new(Silent), Arc::clone(&stop));
        let stopper = thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            stop.store(true, Ordering::Relaxed);
        });
        assert_eq!(typed(), None);
        stopper.join().unwrap();
        // Text that isn't text ends the typing too.
        let stop = Arc::new(AtomicBool::new(false));
        let mut typed = typed_lines(Cursor::new(vec![0xff, 0xfe, b'\n', b'y', b'\n']), stop);
        assert_eq!(typed(), None);
    }
}
