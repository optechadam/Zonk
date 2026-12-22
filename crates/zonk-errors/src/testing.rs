//! Checks for every area's errors, for the tests in each crate that has some. Turned on by the
//! `test-fixtures` feature.

use std::collections::BTreeSet;

use crate::ZonkError;

/// The most letters a message can have, so it fits on a phone without scrolling.
pub const LONGEST_MESSAGE: usize = 120;

/// Words that mean a message is talking like a computer, not to a kid.
const TECHNICAL: [&str; 8] = [
    "gpio",
    "error",
    "errno",
    "failed",
    "invalid",
    "null",
    "timeout",
    "exception",
];

/// Makes the list of every error of one type, with a match that has an arm for each error
/// listed. The match fails to compile if an error is left out, so a new error can't miss the
/// tests that check them all. The type must be in scope:
/// `every![RunError: TooManyRunning { most: 8 }, RunBroke { why }]`.
#[macro_export]
macro_rules! every {
    ($kind:ident: $($name:ident $({ $($fields:tt)* })?),* $(,)?) => {{
        fn every_one_is_listed(error: &$kind) {
            match error {
                $($kind::$name { .. } => {})*
            }
        }
        let _ = every_one_is_listed;
        vec![$($kind::$name $({ $($fields)* })?),*]
    }};
}

/// Whether a message fits, counted in letters, not bytes.
#[must_use]
pub fn short_enough(message: &str) -> bool {
    message.chars().count() <= LONGEST_MESSAGE
}

/// Checks every error of an area: codes are their own, lowercase and the first word of the log
/// text, and messages are short, plain, in sentence case and have no exclamation marks but in
/// ZONK!. A message may start with one of `chosen_names`, names that a kid or teacher chose and
/// that keep the case they wrote them in. Panics, naming the error, at the first that isn't.
pub fn check_every(errors: &[ZonkError], chosen_names: &[&str]) {
    let mut codes = BTreeSet::new();
    for error in errors {
        let code = error.code();
        assert!(codes.insert(code), "two errors share {code}");
        assert!(
            code.chars()
                .all(|letter| letter.is_ascii_lowercase() || letter == '_'),
            "{code}"
        );
        let text = error.to_string();
        assert_eq!(text.split(' ').next(), Some(code), "{text}");
        let message = error.message();
        assert!(short_enough(&message), "too long: {message}");
        for word in TECHNICAL {
            assert!(
                !message.to_lowercase().contains(word),
                "{word} in: {message}"
            );
        }
        let first = message.chars().next().unwrap_or(' ');
        assert!(
            !first.is_lowercase() || chosen_names.iter().any(|name| message.starts_with(name)),
            "starts in lowercase: {message}"
        );
        assert!(
            !message.replace("ZONK!", "").contains('!'),
            "an exclamation mark: {message}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_measured_in_letters_not_bytes() {
        let at_most = format!("It is 20 °C. {}", "a".repeat(LONGEST_MESSAGE - 13));
        assert_eq!(at_most.chars().count(), LONGEST_MESSAGE);
        assert!(short_enough(&at_most), "{at_most}");
        assert!(!short_enough(&format!("{at_most}a")));
    }

    #[test]
    fn plain_errors_pass() {
        check_every(
            &[
                ZonkError::EmptySlot,
                ZonkError::DividedByZero,
                ZonkError::FunctionHasNoBlocks {
                    function: "blink".into(),
                },
            ],
            &["blink"],
        );
    }

    #[test]
    #[should_panic(expected = "two errors share empty_slot")]
    fn a_code_used_twice_is_refused() {
        check_every(&[ZonkError::EmptySlot, ZonkError::EmptySlot], &[]);
    }

    #[test]
    #[should_panic(expected = "error in:")]
    fn a_technical_word_is_refused() {
        check_every(
            &[ZonkError::FunctionTwice {
                function: "error".into(),
            }],
            &[],
        );
    }

    #[test]
    #[should_panic(expected = "starts in lowercase")]
    fn a_message_in_lowercase_is_refused_unless_it_starts_with_a_chosen_name() {
        check_every(
            &[ZonkError::FunctionHasNoBlocks {
                function: "blink".into(),
            }],
            &[],
        );
    }

    #[test]
    #[should_panic(expected = "too long")]
    fn a_long_message_is_refused() {
        check_every(
            &[ZonkError::FunctionTwice {
                function: "a".repeat(LONGEST_MESSAGE),
            }],
            &[],
        );
    }
}
