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
    /// `zonk run`, when the blocks are done but a part is still on, so the run goes on until it is
    /// stopped.
    STILL_ON_IN_THE_TERMINAL =
        "Your blocks are done, but something is still on. Press Ctrl+C to stop it.";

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

    // What `zonk serve` says about who can open the editor.

    /// Only the computer Zonk runs on can open the editor.
    EDITOR_ONLY_HERE =
        "Only this computer can open it. To let others in, add --listen 0.0.0.0, or set address in \
         zonk.toml.";
    /// Any computer on the network can open the editor.
    EDITOR_ON_THE_NETWORK = "Other computers on the network can open it.";

    // Notes in the console.

    /// A servo was told to turn past one of its ends. The engine puts the angle it went to and
    /// the angle asked for where `{went}` and `{asked}` are.
    SERVO_PAST_END =
        "The servo turns from 0 to 180 degrees, so it went to {went} instead of {asked}.";
    /// A socket was told to be on for less than none of the time, or more than all of it. The
    /// engine puts the percentage it went to and the one asked for where `{went}` and `{asked}`
    /// are.
    PERCENT_PAST_END =
        "A socket can be on from 0 to 100 percent of the time, so it went to {went} instead of \
         {asked}.";

    // What `zonk test` prints. A line that begins with two spaces is one of a list under the
    // line before it.

    /// The light stopped blinking, or a dimmed one was turned off.
    TEST_LIGHT_DONE = "Done. The light should be off.";
    /// The button went down.
    TEST_PRESSED = "  pressed";
    /// The button came up.
    TEST_LET_GO = "  let go";
    /// The servo was let go.
    TEST_SERVO_DONE = "Done. The arm should turn by hand now.";
    /// What the LED strip does after each LED was lit on its own.
    TEST_STRIP_THEN = "Then all of them turn red, green and blue, a second each.";
    /// The LED strip was turned off.
    TEST_STRIP_DONE = "Done. The LEDs should be dark.";
    /// The buzzer played its tune.
    TEST_SONG_DONE = "Done. That was Jingle Bells.";
    /// The distance sensor has no distance to give yet.
    TEST_WAITING = "  waiting";
    /// What to do while an analog sensor is read.
    TEST_ANALOG = "Cover the sensor, turn the knob or clap, and watch the level change.";
    /// The analog sensor has no level to give yet.
    TEST_NO_READING = "  no reading yet";
    /// What to do while a temperature and humidity sensor is read.
    TEST_AIR = "Breathe on the sensor, and watch the humidity go up.";
    /// What the screen shows first.
    TEST_SCREEN_TEXT = "The screen should say \"Hello from Zonk\" and \"Line 2: 21°C\".";
    /// The screen was cleared.
    TEST_SCREEN_EMPTY = "Now the screen should be empty.";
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

/// The editor can be opened, and on which port.
#[must_use]
pub fn editor_ready(port: u16) -> String {
    format!("The editor is ready on port {port}. Press Ctrl+C to stop.")
}

/// `zonk test light` is about to blink a light.
#[must_use]
pub fn test_light(socket: &str, blinks: u32) -> String {
    format!("The light on {socket} blinks {blinks} times.")
}

/// `zonk test button` is about to watch a button, and whether it is down now.
#[must_use]
pub fn test_button(pressed: bool, socket: &str, seconds: u64) -> String {
    format!("Pressed now: {pressed}. Press the button on {socket}; you have {seconds} seconds.")
}

/// How many times the button went down.
#[must_use]
pub fn test_presses(presses: u32) -> String {
    format!("Done. I counted {presses} presses.")
}

/// `zonk test servo` is about to turn a servo.
#[must_use]
pub fn test_servo(socket: &str, places: usize, seconds: u64) -> String {
    format!("The servo on {socket} turns to {places} places, {seconds} seconds each.")
}

/// Where the servo turns next. `place` says it in words, such as "the middle".
#[must_use]
pub fn test_servo_place(degrees: f64, place: &str) -> String {
    format!("  {degrees:.0} degrees: {place}")
}

/// `zonk test dim` is about to dim a light.
#[must_use]
pub fn test_dim(socket: &str, steps: usize, seconds: u64) -> String {
    format!("The light on {socket} goes through {steps} brightnesses, {seconds} seconds each.")
}

/// How bright the light is next. `look` says it in words, such as "about half as bright".
#[must_use]
pub fn test_dim_step(percent: f64, look: &str) -> String {
    format!("  on {percent:.0} percent of the time: {look}")
}

/// `zonk test strip` is about to light an LED strip. `last` is the number of its last LED.
#[must_use]
pub fn test_strip(socket: &str, last: u8) -> String {
    format!("Each LED on {socket} lights white on its own, from LED 0 to LED {last}.")
}

/// Every LED of the strip turns one color, such as "red".
#[must_use]
pub fn test_strip_color(color: &str) -> String {
    format!("  all {color}")
}

/// How long the buzzer took to go quiet.
#[must_use]
pub fn test_silent(microseconds: u128) -> String {
    format!("Silent {microseconds} microseconds after asking.")
}

/// One distance.
#[must_use]
pub fn test_distance(cm: f64) -> String {
    format!("  {cm:.1} cm")
}

/// A distance that couldn't be read, and why, as the message of its error.
#[must_use]
pub fn test_no_distance(why: &str) -> String {
    format!("  {why}")
}

/// How the distance sensor's pings went.
#[must_use]
pub fn test_pings(pings: u32, no_answer: u32, late: u32) -> String {
    format!("{pings} pings: {no_answer} without an answer, {late} too late to time.")
}

/// One level from an analog sensor.
#[must_use]
pub fn test_level(level: f64) -> String {
    format!("  {level:.1}")
}

/// What the sensor's wire did during one reading, for whoever is finding out why readings are
/// thrown away.
fn wire(edges: usize, missed: u32) -> String {
    format!("({edges} edges, {missed} missed)")
}

/// One good reading of temperature and humidity.
#[must_use]
pub fn test_air(celsius: f64, humidity: f64, edges: usize, missed: u32) -> String {
    format!(
        "  {celsius:.1} °C, humidity {humidity:.0}%  {}",
        wire(edges, missed)
    )
}

/// A reading thrown away because it was cut short.
#[must_use]
pub fn test_air_cut_short(bits: usize, edges: usize, missed: u32) -> String {
    format!("  thrown away: {bits} bits of 40  {}", wire(edges, missed))
}

/// A reading thrown away because its check didn't add up.
#[must_use]
pub fn test_air_bad_check(edges: usize, missed: u32) -> String {
    format!(
        "  thrown away: the check didn't match  {}",
        wire(edges, missed)
    )
}

/// A reading thrown away because no room is that hot, cold, dry or damp.
#[must_use]
pub fn test_air_out_of_range(edges: usize, missed: u32) -> String {
    format!(
        "  thrown away: numbers out of range  {}",
        wire(edges, missed)
    )
}

/// How many of the readings of temperature and humidity were good.
#[must_use]
pub fn test_air_tries(tries: u32, good: u32) -> String {
    format!("{tries} tries: {good} good.")
}

/// The color the screen's light turns next, such as "red".
#[must_use]
pub fn test_screen_light(color: &str) -> String {
    format!("The light should be {color}.")
}

/// The I2C bus answered, and what on it did, by address. Nothing may have.
#[must_use]
pub fn test_bus(answering: &[String]) -> String {
    let answering = if answering.is_empty() {
        "nothing".to_owned()
    } else {
        answering.join(", ")
    };
    format!("The bus works. Answering: {answering}")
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
        editor_ready(8080),
        test_light("D16", 5),
        test_button(false, "D16", 20),
        test_presses(3),
        test_servo("PWM", 5, 2),
        test_servo_place(90.0, "the middle"),
        test_dim("PWM", 4, 2),
        test_dim_step(50.0, "about half as bright"),
        test_strip("D18", 254),
        test_strip_color("red"),
        test_silent(1200),
        test_distance(31.4),
        test_no_distance("I can't hear the distance sensor on D22."),
        test_pings(100, 2, 1),
        test_level(512.5),
        test_air(21.5, 40.0, 84, 0),
        test_air_cut_short(38, 80, 4),
        test_air_bad_check(84, 0),
        test_air_out_of_range(84, 0),
        test_air_tries(15, 14),
        test_screen_light("red"),
        test_bus(&[]),
        test_bus(&["0x04".to_owned(), "0x3e".to_owned()]),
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
    fn what_zonk_test_prints_has_its_values_in_it() {
        assert_eq!(test_bus(&[]), "The bus works. Answering: nothing");
        assert_eq!(
            test_bus(&["0x04".to_owned(), "0x3e".to_owned()]),
            "The bus works. Answering: 0x04, 0x3e"
        );
        assert_eq!(
            test_servo_place(45.0, "a quarter"),
            "  45 degrees: a quarter"
        );
        assert_eq!(
            test_dim_step(10.0, "dim"),
            "  on 10 percent of the time: dim"
        );
        assert_eq!(
            test_air(21.46, 39.6, 84, 2),
            "  21.5 °C, humidity 40%  (84 edges, 2 missed)"
        );
        assert_eq!(
            test_air_cut_short(38, 80, 4),
            "  thrown away: 38 bits of 40  (80 edges, 4 missed)"
        );
        assert_eq!(
            editor_ready(80),
            "The editor is ready on port 80. Press Ctrl+C to stop."
        );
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
