//! Every sentence people read that comes from Rust, other than error messages and the words on
//! blocks. See "Words people read" in `docs/architecture.md`.
//!
//! A sentence that takes no values is a `const`. One that does is a function that takes them as
//! named arguments and gives back the whole sentence, so no call site builds one with `format!`.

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
    // How a run starts.

    /// ZONK! was pressed.
    STARTED_WITH_ZONK = "Started with ZONK!";
    /// Step was pressed, so the project pauses before each block.
    STARTED_STEP_BY_STEP = "Started, one step at a time.";
    /// The Pi turned on, and the project starts with it.
    STARTED_BY_THE_PI = "Started because the Pi turned on.";
    /// `zonk run` was typed in a terminal.
    STARTED_FROM_THE_TERMINAL = "Started from the terminal.";

    // How a run ends.

    /// Every stack came to its end.
    FINISHED = "Finished.";
    /// Stop was pressed, or the run broke and was stopped.
    STOPPED = "Stopped.";
    /// "Stop everything" was pressed.
    STOPPED_WITH_EVERYTHING = "Stopped, along with everything else.";
    /// ZONK! was pressed again.
    STOPPED_TO_START_AGAIN = "Stopped, to start again.";
    /// The project was deleted.
    STOPPED_DELETED = "Stopped, because the project was deleted.";
    /// Zonk itself is stopping.
    STOPPED_ZONK_TURNED_OFF = "Stopped, because Zonk was turned off.";
    /// The blocks changed, so it no longer runs what they say.
    STOPPED_BLOCKS_CHANGED = "Stopped, because the blocks changed.";
    /// It asked a question in a terminal nobody can type in any more.
    STOPPED_NOTHING_TO_ANSWER = "Stopped, because nothing is left to answer.";

    // While it runs.

    /// The console had more lines than it keeps.
    LINES_LEFT_OUT = "I left out some lines, because there were too many.";
    /// The first line of `zonk run`.
    RUNNING_IN_THE_TERMINAL = "Running. Press Ctrl+C to stop.";

    // What to type instead, after "I don't understand that."

    /// Anything typed after `zonk` that isn't a command.
    TRY_HELP = "Try: zonk help";
    /// A word after `zonk` that isn't UTF-8, as a Linux file name can be.
    WORD_NOT_TEXT = "One of the words isn't text I can read. Try: zonk help";
    /// A password typed on the command line, where others could see it.
    PASSWORD_BY_ITSELF = "Type --password by itself, and I'll ask you for it.";
    /// `zonk lessons check` without a zip or folder, or with something else.
    NOT_A_PATHWAY = "Give the pathway's zip or folder. Try: zonk lessons check week.zip";
    /// Anything typed after `zonk-lessons`, on a teacher's computer, that isn't a command.
    LESSONS_TRY_HELP = "Try: zonk-lessons help";
    /// A word after `zonk-lessons` that isn't text the system can give.
    LESSONS_WORD_NOT_TEXT = "One of the words isn't text I can read. Try: zonk-lessons help";
    /// `zonk-lessons check` without a zip or folder, or with something else.
    LESSONS_NOT_A_PATHWAY = "Give the pathway's zip or folder. Try: zonk-lessons check week.zip";

    // Asking for a password. These run on into what is typed, so they end in a space.

    /// Asks for a new password.
    PICK_A_PASSWORD = "Pick a password: ";
    /// Asks for it a second time.
    TYPE_IT_AGAIN = "Type it again: ";
    /// Comes before asking again, after an empty password.
    PASSWORD_WAS_EMPTY = "That was empty. ";
    /// Comes before asking again, after two passwords that didn't match.
    PASSWORDS_NOT_THE_SAME = "Those weren't the same. ";
    /// After too many passwords that didn't match.
    PASSWORDS_NEVER_THE_SAME = "I didn't get the same password twice. Start again.";

    // What `zonk help` says each command and option does. Each is one line of a list.

    /// `zonk` by itself.
    HELP_ABOUT = "Show the version and license";
    /// `zonk serve`.
    HELP_SERVE = "Open the editor for web browsers, until Ctrl+C";
    /// `zonk run`.
    HELP_RUN = "Run one saved project";
    /// `zonk test`.
    HELP_TEST = "Try the parts that are plugged in";
    /// `zonk all-off`.
    HELP_ALL_OFF = "Turn off everything that is plugged in";
    /// `zonk set-name`.
    HELP_SET_NAME = "Give the Pi the name in the teacher's settings. Needs root";
    /// `zonk strip-helper`.
    HELP_STRIP_HELPER = "Light LED strips for the Zonk service. Needs root";
    /// `zonk lessons check`.
    HELP_LESSONS_CHECK = "Check a pathway's zip or folder. Needs no Pi";
    /// `zonk-lessons check`, on a teacher's computer.
    LESSONS_HELP_CHECK = "Check a pathway's zip or folder";
    /// `--modules`.
    HELP_MODULES = "Also use the module files in this folder";
    /// `zonk help`.
    HELP_HELP = "Show this";
    /// `--config`.
    HELP_CONFIG = "Use this settings file, not /etc/zonk/zonk.toml";
    /// `--listen`.
    HELP_LISTEN = "Who can reach it and where: 0.0.0.0:8080, 0.0.0.0 or :8080";
    /// `--password`.
    HELP_PASSWORD = "Pick a password that opens the editor. Zonk asks you for it";
    /// The last line of the help.
    HELP_WITHOUT_OPTIONS =
        "Without options, zonk serve uses /etc/zonk/zonk.toml and the class code on the SD card.";
}

/// A sensor that was lost gives readings again. `part` names it and its socket, such as
/// "distance sensor on D22".
#[must_use]
pub fn answers_again(part: &str) -> String {
    format!("The {part} answers again.")
}

/// An option that needs a value was typed last.
#[must_use]
pub fn type_after(option: &str) -> String {
    format!("Type something after {option}.")
}

/// An option Zonk knows of but can't use with this command.
#[must_use]
pub fn cant_use_yet(option: &str) -> String {
    format!("I can't use {option} yet. {TRY_HELP}")
}

/// Something that looks like an option, which Zonk doesn't know.
#[must_use]
pub fn unknown_option(option: &str) -> String {
    format!("I don't know {option}. {TRY_HELP}")
}

/// Something that looks like an option after `zonk-lessons`, which it doesn't know.
#[must_use]
pub fn lessons_unknown_option(option: &str) -> String {
    format!("I don't know {option}. {LESSONS_TRY_HELP}")
}

/// A word on its own after `zonk serve`, which may be a settings file.
#[must_use]
pub fn maybe_a_settings_file(word: &str) -> String {
    format!("If {word} is a settings file, type --config {word}.")
}

/// What came after `--listen` isn't an address or a port.
#[must_use]
pub fn not_an_address(text: &str) -> String {
    format!("{text} isn't an address. Try 0.0.0.0:8080, 0.0.0.0 or :8080.")
}

/// A pathway that `zonk lessons check` read with nothing wrong in it.
#[must_use]
pub fn pathway_fine(tabs: usize, lessons: usize) -> String {
    let tabs = if tabs == 1 {
        "1 tab".to_owned()
    } else {
        format!("{tabs} tabs")
    };
    let lessons = if lessons == 1 {
        "1 lesson".to_owned()
    } else {
        format!("{lessons} lessons")
    };
    format!("No problems found in {tabs} and {lessons}.")
}

/// A pathway that `zonk lessons check` can't read at all, and why, in the teacher's words.
#[must_use]
pub fn pathway_unreadable(why: &str) -> String {
    format!("I can't read this pathway: {why}.")
}

/// Every sentence, with sample values filled in, and the sample values themselves, which keep
/// the case they were typed in.
#[cfg(test)]
fn every() -> (Vec<String>, Vec<&'static str>) {
    let samples = vec![
        "distance sensor on D22",
        "--colour",
        "--config",
        "alarm.toml",
    ];
    let mut every: Vec<String> = SENTENCES.iter().map(|&text| text.to_owned()).collect();
    every.extend([
        answers_again(samples[0]),
        type_after(samples[1]),
        cant_use_yet(samples[2]),
        unknown_option(samples[1]),
        lessons_unknown_option(samples[1]),
        maybe_a_settings_file(samples[3]),
        not_an_address(samples[3]),
        pathway_fine(2, 5),
        pathway_fine(1, 1),
        pathway_unreadable("there is no Pathway.md at the top of the pathway"),
    ]);
    (every, samples)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::testing::check_plain;

    #[test]
    fn every_sentence_is_short_plain_and_in_sentence_case() {
        let (every, samples) = every();
        for sentence in &every {
            check_plain(sentence, &samples);
        }
    }

    #[test]
    fn no_two_sentences_are_the_same() {
        let (every, _) = every();
        let different: BTreeSet<_> = every.iter().collect();
        assert_eq!(different.len(), every.len());
    }

    #[test]
    fn a_checked_pathway_counts_its_tabs_and_lessons() {
        assert_eq!(
            pathway_fine(2, 5),
            "No problems found in 2 tabs and 5 lessons."
        );
        assert_eq!(
            pathway_fine(1, 1),
            "No problems found in 1 tab and 1 lesson."
        );
        assert_eq!(
            pathway_unreadable("the tab Day has no lessons"),
            "I can't read this pathway: the tab Day has no lessons."
        );
    }

    #[test]
    fn values_go_where_they_belong_in_the_sentence() {
        assert_eq!(
            answers_again("distance sensor on D22"),
            "The distance sensor on D22 answers again."
        );
        assert_eq!(
            cant_use_yet("--config"),
            "I can't use --config yet. Try: zonk help"
        );
        assert_eq!(
            maybe_a_settings_file("alarm.toml"),
            "If alarm.toml is a settings file, type --config alarm.toml."
        );
    }

    #[test]
    #[should_panic(expected = "starts in lowercase")]
    fn a_sentence_in_lowercase_fails_the_check() {
        check_plain("stopped.", &[]);
    }
}
