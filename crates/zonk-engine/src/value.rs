//! What blocks pass to each other: a number, some text, or true or false.

use std::{cmp::Ordering, fmt};

use zonk_errors::ZonkError;

/// A value. Numbers are never infinite or "not a number".
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A number.
    Number(f64),
    /// Some text.
    Text(String),
    /// True or false.
    Truth(bool),
}

impl Value {
    /// A number, with one too big to hold moved to the biggest there is.
    #[must_use]
    pub fn number(number: f64) -> Self {
        Self::Number(if number.is_nan() {
            0.0
        } else {
            number.clamp(f64::MIN, f64::MAX)
        })
    }

    /// This value as a number. Text that isn't a number counts as 0.
    #[must_use]
    pub fn as_number(&self) -> f64 {
        self.exact_number().unwrap_or(0.0)
    }

    /// Whether this value counts as true: not 0, not empty, and not the word "false".
    #[must_use]
    pub fn as_truth(&self) -> bool {
        match self {
            Self::Number(number) => *number != 0.0,
            Self::Text(text) => {
                !(text.is_empty() || text == "0" || text.eq_ignore_ascii_case("false"))
            }
            Self::Truth(truth) => *truth,
        }
    }

    /// Adds two values as numbers.
    #[must_use]
    pub fn plus(&self, other: &Self) -> Self {
        Self::number(self.as_number() + other.as_number())
    }

    /// Takes the other value away from this one.
    #[must_use]
    pub fn minus(&self, other: &Self) -> Self {
        Self::number(self.as_number() - other.as_number())
    }

    /// Multiplies two values as numbers.
    #[must_use]
    pub fn times(&self, other: &Self) -> Self {
        Self::number(self.as_number() * other.as_number())
    }

    /// Divides this value by the other. `DividedByZero` if the other is 0.
    pub fn divided_by(&self, other: &Self) -> Result<Self, ZonkError> {
        Ok(Self::number(self.as_number() / divisor(other)?))
    }

    /// What is left after dividing, with the sign of the divisor. `DividedByZero` if that is 0.
    pub fn remainder_of(&self, other: &Self) -> Result<Self, ZonkError> {
        let divisor = divisor(other)?;
        let left = self.as_number() % divisor;
        let wrong_sign = left != 0.0 && (left < 0.0) != (divisor < 0.0);
        Ok(Self::number(if wrong_sign { left + divisor } else { left }))
    }

    /// The nearest whole number. Halves go up.
    #[must_use]
    pub fn rounded(&self) -> Self {
        let number = self.as_number();
        let below = number.floor();
        Self::number(if number - below >= 0.5 {
            below + 1.0
        } else {
            below
        })
    }

    /// Compares as numbers if both are numbers, otherwise as text, ignoring capitals.
    #[must_use]
    pub fn compare(&self, other: &Self) -> Ordering {
        if let (Some(left), Some(right)) = (self.exact_number(), other.exact_number())
            && let Some(order) = left.partial_cmp(&right)
        {
            return order;
        }
        let (left, right) = (self.to_string(), other.to_string());
        left.to_lowercase().cmp(&right.to_lowercase())
    }

    fn exact_number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            Self::Text(text) => text
                .trim()
                .parse()
                .ok()
                .filter(|number: &f64| number.is_finite()),
            Self::Truth(truth) => Some(f64::from(u8::from(*truth))),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // Adding 0 turns "-0" into "0".
            Self::Number(number) => write!(formatter, "{}", number + 0.0),
            Self::Text(text) => formatter.write_str(text),
            Self::Truth(truth) => write!(formatter, "{truth}"),
        }
    }
}

fn divisor(value: &Value) -> Result<f64, ZonkError> {
    let number = value.as_number();
    if number == 0.0 {
        Err(ZonkError::DividedByZero)
    } else {
        Ok(number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(number: f64) -> Value {
        Value::Number(number)
    }

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    #[test]
    fn text_counts_as_a_number_only_if_it_is_one() {
        for (words, expected) in [("12", 12.0), (" -1.5 ", -1.5), ("1e3", 1_000.0)] {
            assert_eq!(number(text(words).as_number()), number(expected));
        }
        for words in ["", " ", "cat", "12 cats", "inf", "NaN", "1e999"] {
            assert_eq!(number(text(words).as_number()), number(0.0), "{words}");
        }
        assert_eq!(number(Value::Truth(true).as_number()), number(1.0));
    }

    #[test]
    fn empty_zero_and_false_are_not_true() {
        for value in [
            number(0.0),
            text(""),
            text("0"),
            text("False"),
            Value::Truth(false),
        ] {
            assert!(!value.as_truth(), "{value:?}");
        }
        for value in [number(-1.0), text("no"), text(" "), Value::Truth(true)] {
            assert!(value.as_truth(), "{value:?}");
        }
    }

    #[test]
    fn arithmetic_uses_numbers() {
        assert_eq!(text("2").plus(&number(3.0)), number(5.0));
        assert_eq!(number(2.0).minus(&text("cat")), number(2.0));
        assert_eq!(number(4.0).times(&number(2.5)), number(10.0));
        assert_eq!(number(1.0).divided_by(&number(4.0)), Ok(number(0.25)));
    }

    #[test]
    fn dividing_by_zero_is_an_error() {
        for zero in [number(0.0), number(-0.0), text("cat"), Value::Truth(false)] {
            assert_eq!(number(1.0).divided_by(&zero), Err(ZonkError::DividedByZero));
            assert_eq!(
                number(1.0).remainder_of(&zero),
                Err(ZonkError::DividedByZero)
            );
        }
    }

    #[test]
    fn a_remainder_has_the_sign_of_the_divisor() {
        for (left, right, expected) in [
            (7.0, 3.0, 1.0),
            (-7.0, 3.0, 2.0),
            (7.0, -3.0, -2.0),
            (-7.0, -3.0, -1.0),
            (6.0, -3.0, 0.0),
        ] {
            assert_eq!(
                number(left).remainder_of(&number(right)),
                Ok(number(expected))
            );
        }
    }

    #[test]
    fn halves_round_up() {
        for (before, after) in [(2.5, 3.0), (-2.5, -2.0), (2.4, 2.0), (-2.6, -3.0)] {
            assert_eq!(number(before).rounded(), number(after));
        }
        assert_eq!(number(0.499_999_999_999_999_94).rounded(), number(0.0));
    }

    #[test]
    fn huge_answers_stay_numbers() {
        assert_eq!(number(f64::MAX).times(&number(10.0)), number(f64::MAX));
        assert_eq!(number(f64::MIN).plus(&number(f64::MIN)), number(f64::MIN));
        assert_eq!(
            number(1.0).divided_by(&number(1e-320)),
            Ok(number(f64::MAX))
        );
        assert_eq!(Value::number(f64::NAN), number(0.0));
    }

    #[test]
    fn comparing_uses_numbers_first_then_text() {
        assert_eq!(text("10").compare(&number(9.0)), Ordering::Greater);
        assert_eq!(text("10").compare(&text("9 cats")), Ordering::Less);
        assert_eq!(text("CAT").compare(&text("cat")), Ordering::Equal);
        assert_eq!(text("").compare(&number(0.0)), Ordering::Less);
        assert_eq!(text("true").compare(&Value::Truth(true)), Ordering::Equal);
    }

    #[test]
    fn values_read_naturally() {
        for (value, expected) in [
            (number(3.0), "3"),
            (number(0.25), "0.25"),
            (number(-0.0), "0"),
            (text("Hi"), "Hi"),
            (Value::Truth(true), "true"),
        ] {
            assert_eq!(value.to_string(), expected);
        }
    }
}
