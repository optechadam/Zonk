//! Every sentence this program says that isn't an error message, written the way the `words`
//! module of `zonk-errors` writes Zonk's own: a `const` if it takes no values, or a function
//! that gives back the whole sentence. They are kept here, apart from the program that runs on
//! the Pi, which never says them.

/// Declares sentences that take no values, and lists them for the voice test.
macro_rules! sentences {
    ($($(#[$doc:meta])* $name:ident = $text:literal;)*) => {
        $($(#[$doc])* pub const $name: &str = $text;)*

        /// Every sentence that takes no values.
        #[cfg(test)]
        const SENTENCES: &[&str] = &[$($name),*];
    };
}

sentences! {
    // What to type instead, after "I don't understand that."

    /// Anything typed after `zonk-pi-test` that isn't understood.
    TRY_HELP = "Try: zonk-pi-test help";
    /// A word that isn't UTF-8, as a Linux file name can be.
    WORD_NOT_TEXT = "One of the words isn't text I can read. Try: zonk-pi-test help";
    /// The address or the folder is missing, or there is a word too many.
    NEEDS_PI_AND_CHECKS = "Give the Pi's address and the folder of checks. Try: zonk-pi-test zonk.local checks";
    /// The address isn't one a Pi can have.
    NOT_AN_ADDRESS = "Give the Pi's address like zonk.local or 192.0.2.1:8080.";
    /// The address starts with `https://`.
    ONLY_HTTP = "I can only use http, which is what a Pi on your own network speaks.";

    // `zonk-pi-test help`.

    /// What the program does with an address and a folder.
    HELP_RUN = "Run each check in the folder on that Pi";
    /// What `--no-questions` does.
    HELP_NO_QUESTIONS = "Leave out the checks that need a person";
    /// What `help` does.
    HELP_HELP = "Show this";
    /// Where the class code comes from.
    HELP_CLASS_CODE = "The class code comes from ZONK_CLASS_CODE, or I ask you for it.";

    // Asking.

    /// Asks for the class code. What is typed isn't shown.
    CLASS_CODE_PROMPT = "Class code: ";
    /// Before a check that needs a person.
    READY = "Press Enter to start, or type skip.";
    /// After something typed that isn't an answer to [`READY`].
    READY_AGAIN = "I didn't get that. Press Enter to start, or type skip.";
    /// The project has started, so this is the time to watch the part.
    RUNNING_NOW = "It is running now.";
    /// After a question.
    HOW_TO_ANSWER = "Type yes, no or skip.";
    /// After something typed that isn't an answer.
    ANSWER_AGAIN = "I didn't get that. Type yes, no or skip.";

    // What a check found.

    /// The run was stopped by something other than this program.
    STOPPED_BY_SOMETHING_ELSE = "Something else stopped it before it came to its end.";
    /// The connection went away while the project ran.
    LOST_THE_PI = "I lost the Pi while the project ran. Is it still on?";
    /// Ctrl+C was pressed while the check ran.
    CUT_SHORT = "Ctrl+C was pressed, so I stopped it.";
    /// `--no-questions` left the check out.
    NEEDS_A_PERSON = "It needs a person, so I left it out.";
    /// The person typed skip before it started.
    SKIPPED_BEFORE_START = "You skipped it before it started.";
    /// The report ends early.
    STOPPED_EARLY = "I stopped early, so the checks after these didn't run.";

    // The words for how a check went, and for an answer.

    /// Everything matched, and the person said yes if asked.
    PASSED = "passed";
    /// Something didn't match, or the person said no.
    DID_NOT_PASS = "did not pass";
    /// Nobody said what happened.
    SKIPPED = "skipped";
    /// The person saw what the question asks.
    YES = "yes";
    /// The person didn't.
    NO = "no";
}

/// One thing, or several of them: "1 check", "3 checks".
fn count(number: usize, one: &str) -> String {
    if number == 1 {
        format!("1 {one}")
    } else {
        format!("{number} {one}s")
    }
}

/// An option that needs a value after it, or isn't known.
#[must_use]
pub fn unknown_option(option: &str) -> String {
    format!("I don't know {option}. {TRY_HELP}")
}

/// The first line for a check: its name.
#[must_use]
pub fn check_starts(name: &str) -> String {
    format!("Check: {name}")
}

/// What to plug in for a check.
#[must_use]
pub fn plug_in(part: &str, socket: &str) -> String {
    format!("Plug in: {part} in {socket}")
}

/// The top of the report.
#[must_use]
pub fn report_for(pi: &str, version: &str) -> String {
    format!("Report for {pi}, Zonk {version}")
}

/// A check's name and how it went.
#[must_use]
pub fn check_went(name: &str, went: &str) -> String {
    format!("{name}: {went}")
}

/// A line the project printed in the console.
#[must_use]
pub fn zonk_printed(line: &str) -> String {
    format!("Zonk printed: {line}")
}

/// A problem the project had, or how it ended, in Zonk's own words.
#[must_use]
pub fn zonk_said(message: &str) -> String {
    format!("Zonk said: {message}")
}

/// A question and the person's answer.
#[must_use]
pub fn answered(question: &str, answer: &str) -> String {
    format!("{question} {answer}")
}

/// The last line of the report.
#[must_use]
pub fn totals(passed: usize, not_passed: usize, skipped: usize) -> String {
    let checks = count(
        passed.saturating_add(not_passed).saturating_add(skipped),
        "check",
    );
    format!("{checks}: {passed} passed, {not_passed} did not pass, {skipped} skipped.")
}

/// The project didn't come to its end in time.
#[must_use]
pub fn still_running(seconds: f64) -> String {
    format!("It was still running after {seconds} seconds, so I stopped it.")
}

/// A project that needn't end didn't show everything in time.
#[must_use]
pub fn ran_out(seconds: f64) -> String {
    format!("After {seconds} seconds it still hadn't shown everything I wanted.")
}

/// A printed line that isn't the one wanted.
#[must_use]
pub fn wrong_line(line: usize, wanted: &str, printed: &str) -> String {
    format!("Line {line} should be \"{wanted}\", but Zonk printed \"{printed}\".")
}

/// A wanted line that was never printed.
#[must_use]
pub fn missing_line(line: usize, wanted: &str) -> String {
    format!("Line {line} should be \"{wanted}\", but Zonk printed nothing more.")
}

/// A line printed after the last one wanted.
#[must_use]
pub fn extra_line(line: usize, printed: &str) -> String {
    format!("Zonk should have stopped printing before line {line}: \"{printed}\".")
}

/// Lines went by faster than the live view shows them.
#[must_use]
pub fn lines_missed(lines: u64) -> String {
    let lines = count(usize::try_from(lines).unwrap_or(usize::MAX), "line");
    format!("Zonk printed {lines} faster than I could read, so I can't compare them.")
}

/// A variable that holds something else.
#[must_use]
pub fn wrong_variable(name: &str, wanted: &str, held: &str) -> String {
    format!("The variable {name} should be {wanted}, but it was {held}.")
}

/// A variable the live view never showed.
#[must_use]
pub fn no_variable(name: &str) -> String {
    format!("I never saw a variable called {name} while the project ran.")
}

/// A message Zonk should have shown.
#[must_use]
pub fn never_said(message: &str) -> String {
    format!("Zonk should have said \"{message}\", but it didn't.")
}

/// A problem Zonk showed that the check doesn't ask for.
#[must_use]
pub fn unwanted_problem(message: &str) -> String {
    format!("The check doesn't want this problem: {message}")
}

/// A project of this program's own that is still on the Pi.
#[must_use]
pub fn left_behind(project: &str) -> String {
    format!("I couldn't take my project {project} off the Pi. Delete it in the editor.")
}

/// Every sentence here, the ones that take values filled in with samples.
#[cfg(test)]
fn every() -> Vec<String> {
    let mut every: Vec<String> = SENTENCES.iter().map(|&text| text.to_owned()).collect();
    every.extend([
        unknown_option("--fast"),
        check_starts("LED blinks"),
        plug_in("LED", "D16"),
        report_for("zonk-07", "0.4.0"),
        check_went("LED blinks", DID_NOT_PASS),
        zonk_printed("on"),
        zonk_said("Finished."),
        answered("Did the light blink three times?", YES),
        totals(1, 2, 3),
        still_running(10.0),
        ran_out(2.5),
        wrong_line(2, "off", "on"),
        missing_line(3, "on"),
        extra_line(4, "on"),
        lines_missed(120),
        wrong_variable("count", "3", "2"),
        no_variable("count"),
        never_said("I can't divide by zero."),
        unwanted_problem("I can't divide by zero."),
        left_behind("Pi test: LED blinks"),
    ]);
    every
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use zonk_errors::testing::check_plain;

    use super::*;

    #[test]
    fn every_sentence_is_short_plain_and_in_sentence_case() {
        // The words for how a check went and for an answer go inside a line, so they start small.
        let inside = [PASSED, DID_NOT_PASS, SKIPPED, YES, NO];
        for sentence in every() {
            check_plain(&sentence, &inside);
        }
    }

    #[test]
    fn no_two_sentences_are_the_same() {
        let every = every();
        let different: BTreeSet<_> = every.iter().collect();
        assert_eq!(different.len(), every.len());
    }

    #[test]
    fn values_go_where_they_belong() {
        assert_eq!(
            totals(1, 0, 0),
            "1 check: 1 passed, 0 did not pass, 0 skipped."
        );
        assert_eq!(
            totals(1, 2, 3),
            "6 checks: 1 passed, 2 did not pass, 3 skipped."
        );
        assert_eq!(
            wrong_line(2, "off", "on"),
            "Line 2 should be \"off\", but Zonk printed \"on\"."
        );
        assert_eq!(
            lines_missed(1),
            "Zonk printed 1 line faster than I could read, so I can't compare them."
        );
        assert_eq!(
            still_running(2.5),
            "It was still running after 2.5 seconds, so I stopped it."
        );
        assert_eq!(plug_in("LED", "D16"), "Plug in: LED in D16");
    }
}
