//! What blocks pass to each other: a number, a string, a boolean, or a list of one of those. Each
//! value has a type that never changes, and nothing is turned into another type without a block
//! that says so.

use std::{cmp::Ordering, fmt};

use crate::{
    BlockError,
    list::{Full, Item, List, MOST_ITEMS, whole},
    program::UNNAMED_LIST,
};

/// The most letters a string can have, so a script can't fill the Pi's memory.
pub const LONGEST_STRING: usize = 10_000;
/// The most decimal places "format" writes.
const MOST_PLACES: u8 = 10;
/// How much of a string a message shows.
const SHOWN_LETTERS: usize = 20;

/// The type of a value. Each one has its own block shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Type {
    /// Any number, whole or with decimals.
    Number,
    /// Text: letters, digits, spaces and symbols in a row.
    String,
    /// True or false.
    Boolean,
    /// Several values of one type, in order.
    List(Item),
}

/// The name students see.
impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

impl Type {
    /// The name students see.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::String => "string",
            Self::Boolean => "boolean",
            Self::List(Item::Number) => "list of numbers",
            Self::List(Item::String) => "list of strings",
            Self::List(Item::Boolean) => "list of booleans",
        }
    }

    /// The name Blockly's checks use for it, which is also how it is saved for a variable, a
    /// function's input and what a function gives back.
    #[must_use]
    pub const fn check(self) -> &'static str {
        match self {
            Self::Number => "Number",
            Self::String => "String",
            Self::Boolean => "Boolean",
            Self::List(Item::Number) => "ListOfNumber",
            Self::List(Item::String) => "ListOfString",
            Self::List(Item::Boolean) => "ListOfBoolean",
        }
    }

    /// The type with this name in Blockly's checks.
    #[must_use]
    pub fn checked(name: &str) -> Option<Self> {
        let lists = Item::ALL.map(Self::List);
        let all = [Self::Number, Self::String, Self::Boolean].into_iter();
        all.chain(lists).find(|kind| kind.check() == name)
    }

    /// The type of a variable, from the name Blockly saves. Variables saved before types have
    /// no name, and are numbers.
    #[must_use]
    pub fn of_variable(name: &str) -> Option<Self> {
        if name.is_empty() {
            Some(Self::Number)
        } else {
            Self::checked(name)
        }
    }
}

/// A value. Numbers are never infinite or "not a number", strings are never longer than
/// [`LONGEST_STRING`], and lists never have more than [`crate::MOST_ITEMS`] items.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// A number.
    Number(f64),
    /// A string.
    String(String),
    /// True or false.
    Boolean(bool),
    /// A list.
    List(List),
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

    /// A string. `StringTooLong` if it has more than [`LONGEST_STRING`] letters.
    pub fn string(text: String) -> Result<Self, BlockError> {
        if text.chars().count() > LONGEST_STRING {
            return Err(too_long());
        }
        Ok(Self::String(text))
    }

    /// What a variable of this type holds before anything is put in it.
    #[must_use]
    pub fn starting(kind: Type) -> Self {
        match kind {
            Type::Number => Self::Number(0.0),
            Type::String => Self::String(String::new()),
            Type::Boolean => Self::Boolean(false),
            Type::List(item) => Self::List(List::empty(item)),
        }
    }

    /// This value's type.
    #[must_use]
    pub const fn kind(&self) -> Type {
        match self {
            Self::Number(_) => Type::Number,
            Self::String(_) => Type::String,
            Self::Boolean(_) => Type::Boolean,
            Self::List(list) => Type::List(list.item()),
        }
    }

    /// The number. Checking types before a project runs means this is always a number; anything
    /// else counts as 0.
    #[must_use]
    pub const fn as_number(&self) -> f64 {
        match self {
            Self::Number(number) => *number,
            Self::String(_) | Self::Boolean(_) | Self::List(_) => 0.0,
        }
    }

    /// The boolean. Anything else counts as false, as with [`Value::as_number`].
    #[must_use]
    pub const fn as_boolean(&self) -> bool {
        match self {
            Self::Boolean(boolean) => *boolean,
            Self::Number(_) | Self::String(_) | Self::List(_) => false,
        }
    }

    /// The string. Anything else counts as empty, as with [`Value::as_number`].
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::String(text) => text,
            Self::Number(_) | Self::Boolean(_) | Self::List(_) => "",
        }
    }

    /// The list. `None` for any other value.
    #[must_use]
    pub const fn as_list(&self) -> Option<&List> {
        match self {
            Self::List(list) => Some(list),
            Self::Number(_) | Self::String(_) | Self::Boolean(_) => None,
        }
    }

    /// Adds two numbers.
    #[must_use]
    pub fn plus(&self, other: &Self) -> Self {
        Self::number(self.as_number() + other.as_number())
    }

    /// Takes the other number away from this one.
    #[must_use]
    pub fn minus(&self, other: &Self) -> Self {
        Self::number(self.as_number() - other.as_number())
    }

    /// Multiplies two numbers.
    #[must_use]
    pub fn times(&self, other: &Self) -> Self {
        Self::number(self.as_number() * other.as_number())
    }

    /// Divides this number by the other. `DividedByZero` if the other is 0.
    pub fn divided_by(&self, other: &Self) -> Result<Self, BlockError> {
        Ok(Self::number(self.as_number() / divisor(other)?))
    }

    /// What is left after dividing, with the sign of the divisor. `DividedByZero` if that is 0.
    pub fn remainder_of(&self, other: &Self) -> Result<Self, BlockError> {
        let divisor = divisor(other)?;
        let left = self.as_number() % divisor;
        let wrong_sign = left != 0.0 && (left < 0.0) != (divisor < 0.0);
        Ok(Self::number(if wrong_sign { left + divisor } else { left }))
    }

    /// How many whole times the other goes into this number, rounded down, so it fits with
    /// [`Self::remainder_of`]: the other times this, plus the remainder, gives back this number.
    /// `DividedByZero` if the other is 0.
    pub fn whole_part_of(&self, other: &Self) -> Result<Self, BlockError> {
        Ok(Self::number((self.as_number() / divisor(other)?).floor()))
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

    /// Two strings joined, this one first. `StringTooLong` if the answer would be too long.
    pub fn joined(&self, other: &Self) -> Result<Self, BlockError> {
        Self::string(format!("{}{}", self.as_str(), other.as_str()))
    }

    /// This string, a number of times in a row. A fraction is rounded down, and 0 or less gives
    /// an empty string. `StringTooLong` if the answer would be too long.
    pub fn repeated(&self, times: &Self) -> Result<Self, BlockError> {
        let text = self.as_str();
        let mut left = times.as_number().floor();
        if text.is_empty() || left < 1.0 {
            return Ok(Self::String(String::new()));
        }
        if left * count(text) > count_of(LONGEST_STRING) {
            return Err(too_long());
        }
        let mut repeated = String::new();
        while left >= 1.0 {
            repeated.push_str(text);
            left -= 1.0;
        }
        Ok(Self::String(repeated))
    }

    /// Whether the other string is somewhere in this one. Capitals count.
    #[must_use]
    pub fn contains(&self, other: &Self) -> Self {
        Self::Boolean(self.as_str().contains(other.as_str()))
    }

    /// How many letters the string has.
    #[must_use]
    pub fn length(&self) -> Self {
        Self::Number(count(self.as_str()))
    }

    /// How many items the list has.
    #[must_use]
    pub fn list_length(&self) -> Self {
        Self::Number(count_of(self.as_list().map_or(0, List::len)))
    }

    /// This list and another of the same type as one new list, this one's items first.
    /// `ListFull` if the answer would have too many items.
    pub fn list_joined(&self, other: &Self) -> Result<Self, BlockError> {
        let (Some(first), Some(second)) = (self.as_list(), other.as_list()) else {
            return Ok(self.clone());
        };
        let joined = first.joined(second).map_err(|Full| BlockError::ListFull {
            list: UNNAMED_LIST.to_owned(),
            most: MOST_ITEMS,
        })?;
        Ok(Self::List(joined))
    }

    /// The parts of this string between each place a separator comes, as a list of strings. A
    /// separator at either end leaves an empty string there, so joining the parts with the
    /// separator gives the string back. An empty separator gives each letter. `ListFull` if
    /// there are too many parts.
    pub fn split_by(&self, separator: &Self) -> Result<Self, BlockError> {
        let (text, separator) = (self.as_str(), separator.as_str());
        if separator.is_empty() {
            return self.letters();
        }
        strings(text.split(separator).map(str::to_owned))
    }

    /// Each letter of this string, as a list of strings. `ListFull` if there are too many.
    pub fn letters(&self) -> Result<Self, BlockError> {
        strings(self.as_str().chars().map(String::from))
    }

    /// The letter of this string at a position, counting from 0. A position that isn't a whole
    /// number from 0, or that the string doesn't reach, is a mistake.
    pub fn letter_at(&self, position: &Self) -> Result<Self, BlockError> {
        let text = self.as_str();
        let Some(place) = whole(position.as_number()) else {
            let position = position.to_string();
            return Err(BlockError::BadLetterPosition { position });
        };
        let letter = text
            .chars()
            .nth(place)
            .ok_or_else(|| BlockError::NoSuchLetter {
                length: text.chars().count(),
                position: position.to_string(),
            })?;
        Ok(Self::String(letter.into()))
    }

    /// This list's items written one after the other, with a string between them. Each item is
    /// written as "print" writes it alone, so a string has no quotes. `StringTooLong` if the
    /// answer would be too long.
    pub fn list_to_string(&self, between: &Self) -> Result<Self, BlockError> {
        let Some(list) = self.as_list() else {
            return Ok(Self::String(String::new()));
        };
        let between = between.as_str();
        let mut joined = String::new();
        let mut letters = 0_usize;
        for position in 0..list.len() {
            let item = list.get(position).map(|item| item.to_string());
            let item = item.unwrap_or_default();
            let gap = if position > 0 { between } else { "" };
            letters = letters
                .saturating_add(gap.chars().count())
                .saturating_add(item.chars().count());
            if letters > LONGEST_STRING {
                return Err(too_long());
            }
            joined.push_str(gap);
            joined.push_str(&item);
        }
        Ok(Self::String(joined))
    }

    /// This list's items in order as a new list: numbers by size and strings in dictionary
    /// order with capitals counting, as `<` compares them. `down` puts the largest first. A
    /// list of booleans, which has no order students learn, stays as it is.
    #[must_use]
    pub fn sorted(&self, down: bool) -> Self {
        let Some(list) = self.as_list() else {
            return self.clone();
        };
        let mut items: Vec<Self> = (0..list.len()).filter_map(|at| list.get(at)).collect();
        if list.item() != Item::Boolean {
            items.sort_by(|left, right| {
                let order = left.compare(right).unwrap_or(Ordering::Equal);
                if down { order.reverse() } else { order }
            });
        }
        List::of(list.item(), &items).map_or_else(|Full| self.clone(), Self::List)
    }

    /// This list's items from last to first, as a new list.
    #[must_use]
    pub fn reversed(&self) -> Self {
        let Some(list) = self.as_list() else {
            return self.clone();
        };
        let items: Vec<Self> = (0..list.len())
            .rev()
            .filter_map(|at| list.get(at))
            .collect();
        List::of(list.item(), &items).map_or_else(|Full| self.clone(), Self::List)
    }

    /// This value as a message shows it: a string in quotes, cut short if it is long.
    #[must_use]
    pub fn shown(&self) -> String {
        match self {
            Self::String(text) => format!("\"{}\"", start_of(text)),
            Self::Number(_) | Self::Boolean(_) | Self::List(_) => self.to_string(),
        }
    }

    /// The string with every capital made small. `StringTooLong` in the rare case that this
    /// makes it too long.
    pub fn lowercase(&self) -> Result<Self, BlockError> {
        Self::string(self.as_str().to_lowercase())
    }

    /// The number written in the string. `NotANumber` if it isn't one.
    pub fn to_number(&self) -> Result<Self, BlockError> {
        let text = self.as_str();
        read_number(text)
            .map(Self::Number)
            .ok_or_else(|| BlockError::NotANumber {
                text: start_of(text),
            })
    }

    /// Whether the string is a number that [`Value::to_number`] can read.
    #[must_use]
    pub fn is_number(&self) -> Self {
        Self::Boolean(read_number(self.as_str()).is_some())
    }

    /// This value written as a string, as "write in the log" writes it.
    #[must_use]
    pub fn written(&self) -> Self {
        match self {
            Self::String(_) => self.clone(),
            Self::Number(_) | Self::Boolean(_) | Self::List(_) => Self::String(self.to_string()),
        }
    }

    /// This number written with a set number of decimal places, rounded the way students learn
    /// in school: the number as it is written, with halves going away from zero. Places are
    /// rounded to a whole number from 0 to 10.
    #[must_use]
    pub fn formatted(&self, places: &Self) -> Self {
        let wanted = places.rounded().as_number();
        let places = (0..MOST_PLACES)
            .find(|&places| f64::from(places) >= wanted)
            .unwrap_or(MOST_PLACES);
        Self::String(with_places(self.as_number(), usize::from(places)))
    }

    /// How two values of the same type compare. Numbers by size, strings in dictionary order
    /// with capitals counting, and false before true. Two lists are equal when every item is,
    /// and have no order otherwise. `None` for two different types.
    #[must_use]
    pub fn compare(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Self::Number(left), Self::Number(right)) => left.partial_cmp(right),
            (Self::String(left), Self::String(right)) => Some(left.cmp(right)),
            (Self::Boolean(left), Self::Boolean(right)) => Some(left.cmp(right)),
            (Self::List(left), Self::List(right)) => (left == right).then_some(Ordering::Equal),
            (Self::Number(_), Self::String(_) | Self::Boolean(_) | Self::List(_))
            | (Self::String(_), Self::Number(_) | Self::Boolean(_) | Self::List(_))
            | (Self::Boolean(_), Self::Number(_) | Self::String(_) | Self::List(_))
            | (Self::List(_), Self::Number(_) | Self::String(_) | Self::Boolean(_)) => None,
        }
    }
}

/// Numbers are written the shortest way that reads back as the same number, as Python writes
/// them, except that whole numbers have no `.0`.
impl fmt::Display for Value {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => formatter.write_str(&written_number(*number)),
            Self::String(text) => formatter.write_str(text),
            Self::Boolean(boolean) => write!(formatter, "{boolean}"),
            Self::List(list) => write!(formatter, "{list}"),
        }
    }
}

fn written_number(number: f64) -> String {
    // Adding 0 turns "-0" into "0".
    let number = number + 0.0;
    let science = format!("{number:e}");
    let Some((digits, power)) = science.split_once('e') else {
        return number.to_string();
    };
    let power: i32 = power.parse().unwrap_or_default();
    if (-4..16).contains(&power) {
        number.to_string()
    } else {
        let sign = if power < 0 { '-' } else { '+' };
        format!("{digits}e{sign}{:02}", power.unsigned_abs())
    }
}

/// Rounds the number as written, not as stored: 2.675 is stored as 2.67499999..., but a student
/// typed 2.675 and expects 2.68.
fn with_places(number: f64, places: usize) -> String {
    let written = number.abs().to_string();
    let (whole, fraction) = written.split_once('.').unwrap_or((&written, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(fraction.bytes()).collect();
    let point = whole.len();
    let keep = point.saturating_add(places);
    let round_up = digits.get(keep).is_some_and(|&next| next >= b'5');
    digits.resize(keep, b'0');
    if round_up && !carry_one(&mut digits) {
        digits.insert(0, b'1');
    }
    let point = digits.len().saturating_sub(places);
    let mut answer = String::new();
    if number < 0.0 && digits.iter().any(|&digit| digit != b'0') {
        answer.push('-');
    }
    for (place, digit) in digits.iter().enumerate() {
        if place == point {
            answer.push('.');
        }
        answer.push(char::from(*digit));
    }
    answer
}

/// Adds one to the last digit. False if every digit was 9, so a 1 is needed in front.
fn carry_one(digits: &mut [u8]) -> bool {
    for digit in digits.iter_mut().rev() {
        if *digit == b'9' {
            *digit = b'0';
        } else {
            *digit += 1;
            return true;
        }
    }
    false
}

/// A number as students type it: `42`, `-2.5`, `.5` or `1e3`, with spaces around it allowed.
/// The start of a string, to show in a message, with … if there is more.
pub(crate) fn start_of(text: &str) -> String {
    let mut shown: String = text.chars().take(SHOWN_LETTERS).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    shown
}

fn read_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let looks_like_a_number = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte));
    looks_like_a_number
        .then(|| text.parse().ok())
        .flatten()
        .filter(|number: &f64| number.is_finite())
}

fn count(text: &str) -> f64 {
    count_of(text.chars().count())
}

pub(crate) fn count_of(letters: usize) -> f64 {
    u32::try_from(letters).map_or(f64::MAX, f64::from)
}

/// A list of these strings, or `ListFull` if there are too many.
fn strings(items: impl IntoIterator<Item = String>) -> Result<Value, BlockError> {
    let list = List::strings(items).map_err(|Full| BlockError::ListFull {
        list: UNNAMED_LIST.to_owned(),
        most: MOST_ITEMS,
    })?;
    Ok(Value::List(list))
}

fn too_long() -> BlockError {
    BlockError::StringTooLong {
        most: LONGEST_STRING,
    }
}

fn divisor(value: &Value) -> Result<f64, BlockError> {
    let number = value.as_number();
    if number == 0.0 {
        Err(BlockError::DividedByZero)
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

    fn string(text: &str) -> Value {
        Value::String(text.into())
    }

    #[test]
    fn each_type_has_a_name_and_a_starting_value() {
        for (kind, name, starting) in [
            (Type::Number, "number", number(0.0)),
            (Type::String, "string", string("")),
            (Type::Boolean, "boolean", Value::Boolean(false)),
        ] {
            assert_eq!(kind.name(), name);
            assert_eq!(Value::starting(kind), starting);
            assert_eq!(starting.kind(), kind);
        }
    }

    #[test]
    fn each_list_type_is_named_with_its_items_and_starts_empty() {
        for (item, name, check) in [
            (Item::Number, "list of numbers", "ListOfNumber"),
            (Item::String, "list of strings", "ListOfString"),
            (Item::Boolean, "list of booleans", "ListOfBoolean"),
        ] {
            let kind = Type::List(item);
            assert_eq!((kind.name(), kind.to_string().as_str()), (name, name));
            assert_eq!(kind.check(), check);
            assert_eq!(Type::checked(check), Some(kind));
            assert_eq!(Type::of_variable(check), Some(kind));
            let starting = Value::starting(kind);
            assert_eq!(starting, Value::List(List::empty(item)));
            assert_eq!(starting.kind(), kind);
            assert_eq!(starting.to_string(), "[]");
        }
        assert_eq!(Type::checked("Number"), Some(Type::Number));
        assert_eq!(Type::Boolean.check(), "Boolean");
        for unknown in ["", "List", "ListOfList", "ListOfListOfNumber", "number"] {
            assert_eq!(Type::checked(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn two_lists_join_and_a_value_is_shown_for_a_message() {
        assert_eq!(
            list(&[1.0]).list_joined(&list(&[2.0])),
            Ok(list(&[1.0, 2.0]))
        );
        assert_eq!(
            list(&[1.0]).list_joined(&Value::Number(2.0)),
            Ok(list(&[1.0]))
        );
        let half = list(&vec![0.0; crate::MOST_ITEMS / 2 + 1]);
        let full = half.list_joined(&half).unwrap_err();
        assert!(
            zonk_errors::Problem::message(&full)
                .starts_with("The list can hold 1,000 items at most")
        );
        assert_eq!(Value::Number(9.0).shown(), "9");
        assert_eq!(Value::Boolean(true).shown(), "true");
        assert_eq!(Value::String("kiwi".into()).shown(), "\"kiwi\"");
        assert_eq!(list(&[1.0]).shown(), "[1]");
        let long = Value::String("a".repeat(500)).shown();
        assert!(
            long.ends_with("…\"") && long.chars().count() < 100,
            "{long}"
        );
    }

    #[test]
    fn a_list_is_sorted_or_reversed_into_a_new_one() {
        let numbers = list(&[3.0, -1.5, 10.0, 3.0]);
        assert_eq!(numbers.sorted(false), list(&[-1.5, 3.0, 3.0, 10.0]));
        assert_eq!(numbers.sorted(true), list(&[10.0, 3.0, 3.0, -1.5]));
        assert_eq!(numbers.reversed(), list(&[3.0, 10.0, -1.5, 3.0]));
        assert_eq!(numbers, list(&[3.0, -1.5, 10.0, 3.0]));
        // Strings go in the order `<` gives: capitals first, and "10" before "9".
        let strings = words(&["pear", "Fig", "apple", "10", "9"]);
        assert_eq!(
            strings.sorted(false),
            words(&["10", "9", "Fig", "apple", "pear"])
        );
        assert_eq!(
            strings.sorted(true),
            words(&["pear", "apple", "Fig", "9", "10"])
        );
        assert_eq!(
            strings.reversed(),
            words(&["9", "10", "apple", "Fig", "pear"])
        );
        let flags = [Value::Boolean(true), Value::Boolean(false)];
        let flags = Value::List(List::of(Item::Boolean, &flags).unwrap());
        assert_eq!(flags.sorted(false), flags);
        assert_eq!(flags.reversed().to_string(), "[false, true]");
        for empty in [list(&[]), words(&[])] {
            assert_eq!(empty.sorted(false), empty);
            assert_eq!(empty.reversed(), empty);
        }
        assert_eq!(list(&[7.0]).sorted(true), list(&[7.0]));
        assert_eq!(number(1.0).sorted(false), number(1.0));
        assert_eq!(number(1.0).reversed(), number(1.0));
    }

    fn words(items: &[&str]) -> Value {
        Value::List(List::strings(items.iter().map(|&item| item.to_owned())).unwrap())
    }

    #[test]
    fn a_string_splits_at_each_separator() {
        let split = |text: &str, by: &str| string(text).split_by(&string(by));
        assert_eq!(split("a,b,c", ","), Ok(words(&["a", "b", "c"])));
        assert_eq!(split("a, b", ", "), Ok(words(&["a", "b"])));
        assert_eq!(split("no commas", ","), Ok(words(&["no commas"])));
        assert_eq!(split(",a,", ","), Ok(words(&["", "a", ""])));
        assert_eq!(split("a,,b", ","), Ok(words(&["a", "", "b"])));
        assert_eq!(split("", ","), Ok(words(&[""])));
        assert_eq!(split("añb", "ñ"), Ok(words(&["a", "b"])));
        // An empty separator gives each letter.
        assert_eq!(split("añ", ""), Ok(words(&["a", "ñ"])));
        assert_eq!(split("", ""), Ok(words(&[])));
        let thousand = "a,".repeat(crate::MOST_ITEMS - 1);
        let parts = split(&thousand, ",").unwrap();
        assert_eq!(parts.as_list().map(List::len), Some(crate::MOST_ITEMS));
        let full = split(&"a,".repeat(crate::MOST_ITEMS), ",").unwrap_err();
        assert!(zonk_errors::Problem::message(&full).starts_with("The list can hold 1,000 items"));
    }

    #[test]
    fn a_string_gives_its_letters_one_or_all() {
        assert_eq!(string("añ🙂").letters(), Ok(words(&["a", "ñ", "🙂"])));
        assert_eq!(string("").letters(), Ok(words(&[])));
        assert!(string(&"a".repeat(crate::MOST_ITEMS)).letters().is_ok());
        assert!(matches!(
            string(&"a".repeat(crate::MOST_ITEMS + 1)).letters(),
            Err(BlockError::ListFull { .. })
        ));
        let letter = |text: &str, position: f64| string(text).letter_at(&number(position));
        assert_eq!(letter("añ🙂", 0.0), Ok(string("a")));
        assert_eq!(letter("añ🙂", 1.0), Ok(string("ñ")));
        assert_eq!(letter("añ🙂", 2.0), Ok(string("🙂")));
        assert_eq!(
            letter("añ🙂", 3.0),
            Err(BlockError::NoSuchLetter {
                length: 3,
                position: "3".into()
            })
        );
        assert_eq!(
            letter("", 0.0),
            Err(BlockError::NoSuchLetter {
                length: 0,
                position: "0".into()
            })
        );
        for (odd, written) in [(-1.0, "-1"), (1.5, "1.5")] {
            assert_eq!(
                letter("abc", odd),
                Err(BlockError::BadLetterPosition {
                    position: written.into()
                })
            );
        }
    }

    #[test]
    fn a_list_s_items_are_written_as_one_string() {
        let join = |list: &Value, with: &str| list.list_to_string(&string(with));
        assert_eq!(join(&words(&["a", "b", "c"]), ", "), Ok(string("a, b, c")));
        assert_eq!(join(&words(&["a", "b"]), ""), Ok(string("ab")));
        assert_eq!(join(&words(&["only"]), ", "), Ok(string("only")));
        assert_eq!(join(&words(&[]), ", "), Ok(string("")));
        assert_eq!(join(&list(&[1.0, 2.5, -3.0]), "-"), Ok(string("1-2.5--3")));
        let flags = [Value::Boolean(true), Value::Boolean(false)];
        let flags = Value::List(List::of(Item::Boolean, &flags).unwrap());
        assert_eq!(join(&flags, " "), Ok(string("true false")));
        assert_eq!(join(&number(1.0), ","), Ok(string("")));
        // Splitting a string and joining its parts with the same separator gives it back.
        for text in ["a,b,c", ",a,", "", "plain", "a,,b"] {
            let parts = string(text).split_by(&string(",")).unwrap();
            assert_eq!(join(&parts, ","), Ok(string(text)), "{text:?}");
        }
        let half = "a".repeat(LONGEST_STRING / 2);
        assert!(join(&words(&[&half, &half]), "").is_ok());
        assert_eq!(join(&words(&[&half, &half]), "-"), Err(too_long()));
        assert_eq!(join(&words(&[&half, &half, "a"]), ""), Err(too_long()));
    }

    fn list(items: &[f64]) -> Value {
        let values: Vec<Value> = items.iter().copied().map(number).collect();
        Value::List(List::of(Item::Number, &values).unwrap())
    }

    #[test]
    fn lists_are_equal_or_not_and_never_in_order() {
        assert_eq!(
            list(&[1.0, 2.0]).compare(&list(&[1.0, 2.0])),
            Some(Ordering::Equal)
        );
        assert_eq!(list(&[]).compare(&list(&[])), Some(Ordering::Equal));
        assert_eq!(list(&[1.0]).compare(&list(&[2.0])), None);
        assert_eq!(list(&[1.0]).compare(&list(&[1.0, 1.0])), None);
        assert_eq!(list(&[1.0]).compare(&number(1.0)), None);
        let strings = Value::List(List::empty(Item::String));
        assert_eq!(list(&[]).compare(&strings), None);
    }

    #[test]
    fn a_list_is_written_as_print_shows_it_and_is_no_other_type() {
        let numbers = list(&[3.0, 1.5]);
        assert_eq!(numbers.to_string(), "[3, 1.5]");
        assert_eq!(numbers.written(), string("[3, 1.5]"));
        assert_eq!(number(numbers.as_number()), number(0.0));
        assert!(!numbers.as_boolean());
        assert_eq!(numbers.as_str(), "");
        assert_eq!(numbers.as_list().map(List::len), Some(2));
        assert_eq!(number(1.0).as_list(), None);
    }

    #[test]
    fn variables_saved_before_types_are_numbers() {
        assert_eq!(Type::of_variable(""), Some(Type::Number));
        assert_eq!(Type::of_variable("Number"), Some(Type::Number));
        assert_eq!(Type::of_variable("String"), Some(Type::String));
        assert_eq!(Type::of_variable("Boolean"), Some(Type::Boolean));
        assert_eq!(Type::of_variable("number"), None);
        assert_eq!(Type::of_variable("Colour"), None);
    }

    #[test]
    fn a_value_of_another_type_is_never_turned_into_this_one() {
        for value in [string("12"), string("true"), Value::Boolean(true)] {
            assert_eq!(number(value.as_number()), number(0.0), "{value:?}");
        }
        for value in [number(1.0), string("true")] {
            assert!(!value.as_boolean(), "{value:?}");
        }
        assert_eq!(number(5.0).as_str(), "");
        assert!(Value::Boolean(true).as_boolean());
    }

    #[test]
    fn arithmetic_uses_numbers() {
        assert_eq!(number(2.0).plus(&number(3.0)), number(5.0));
        assert_eq!(number(2.0).minus(&number(0.5)), number(1.5));
        assert_eq!(number(4.0).times(&number(2.5)), number(10.0));
        assert_eq!(number(1.0).divided_by(&number(4.0)), Ok(number(0.25)));
    }

    #[test]
    fn dividing_by_zero_is_an_error() {
        for zero in [number(0.0), number(-0.0)] {
            assert_eq!(
                number(1.0).divided_by(&zero),
                Err(BlockError::DividedByZero)
            );
            assert_eq!(
                number(1.0).remainder_of(&zero),
                Err(BlockError::DividedByZero)
            );
            assert_eq!(
                number(1.0).whole_part_of(&zero),
                Err(BlockError::DividedByZero)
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
    fn the_whole_part_rounds_down_so_it_fits_with_the_remainder() {
        for (left, right, expected) in [
            (7.0, 2.0, 3.0),
            (6.0, 2.0, 3.0),
            (1.0, 2.0, 0.0),
            (-7.0, 2.0, -4.0),
            (7.0, -2.0, -4.0),
            (-7.0, -2.0, 3.0),
            (7.5, 2.5, 3.0),
            (0.0, 5.0, 0.0),
        ] {
            let (left, right) = (number(left), number(right));
            assert_eq!(left.whole_part_of(&right), Ok(number(expected)));
            // Whole part times the divisor, plus the remainder, gives back the first number.
            let back = right
                .times(&left.whole_part_of(&right).unwrap())
                .plus(&left.remainder_of(&right).unwrap());
            assert_eq!(back, left);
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
    fn strings_join_and_repeat_as_in_python() {
        assert_eq!(
            string("ice").joined(&string("cream")),
            Ok(string("icecream"))
        );
        assert_eq!(string("").joined(&string("")), Ok(string("")));
        for (times, expected) in [
            (3.0, "hahaha"),
            (2.9, "haha"),
            (1.0, "ha"),
            (0.5, ""),
            (0.0, ""),
            (-2.0, ""),
        ] {
            assert_eq!(string("ha").repeated(&number(times)), Ok(string(expected)));
        }
        assert_eq!(string("").repeated(&number(1e12)), Ok(string("")));
    }

    #[test]
    fn a_string_can_be_as_long_as_the_limit_but_no_longer() {
        let most = || BlockError::StringTooLong { most: 10_000 };
        let longest = "é".repeat(LONGEST_STRING);
        assert!(Value::string(longest.clone()).is_ok());
        assert_eq!(Value::string(format!("{longest}e")), Err(most()));
        assert_eq!(string(&longest).joined(&string("")), Ok(string(&longest)));
        assert_eq!(string(&longest).joined(&string("!")), Err(most()));
        let half = string(&"ab".repeat(2_500));
        assert_eq!(half.repeated(&number(2.0)), Ok(string(&"ab".repeat(5_000))));
        assert_eq!(half.repeated(&number(3.0)), Err(most()));
        assert_eq!(string("ha").repeated(&number(1e9)), Err(most()));
        assert_eq!(string("ha").repeated(&number(f64::MAX)), Err(most()));
    }

    #[test]
    fn contains_length_and_lowercase_look_at_letters() {
        let butterfly = string("Butterfly");
        assert_eq!(butterfly.contains(&string("fly")), Value::Boolean(true));
        assert_eq!(butterfly.contains(&string("butter")), Value::Boolean(false));
        assert_eq!(butterfly.contains(&string("")), Value::Boolean(true));
        assert_eq!(butterfly.length(), number(9.0));
        assert_eq!(string("héllo").length(), number(5.0));
        assert_eq!(string("").length(), number(0.0));
        assert_eq!(
            string("HeLLo ÉCOLE 42").lowercase(),
            Ok(string("hello école 42"))
        );
        let grows = string(&"İ".repeat(LONGEST_STRING));
        assert!(matches!(
            grows.lowercase(),
            Err(BlockError::StringTooLong { .. })
        ));
    }

    #[test]
    fn a_string_turns_into_a_number_only_if_it_is_one() {
        for (text, expected) in [
            ("42", 42.0),
            ("-2.5", -2.5),
            (".5", 0.5),
            ("1e3", 1_000.0),
            ("  7  ", 7.0),
            ("+3", 3.0),
        ] {
            assert_eq!(string(text).to_number(), Ok(number(expected)), "{text}");
            assert_eq!(string(text).is_number(), Value::Boolean(true), "{text}");
        }
        for text in [
            "", " ", "4x", "1,000", "inf", "NaN", "infinity", "1e999", ".", "0x10",
        ] {
            assert_eq!(
                string(text).to_number(),
                Err(BlockError::NotANumber { text: text.into() }),
                "{text}"
            );
            assert_eq!(string(text).is_number(), Value::Boolean(false), "{text}");
        }
    }

    #[test]
    fn a_long_string_that_isnt_a_number_is_cut_short_in_the_message() {
        let long = string(&"x".repeat(50));
        let shown = format!("{}…", "x".repeat(20));
        assert_eq!(
            long.to_number(),
            Err(BlockError::NotANumber { text: shown })
        );
        let exactly = string(&"é".repeat(20));
        let shown = "é".repeat(20);
        assert_eq!(
            exactly.to_number(),
            Err(BlockError::NotANumber { text: shown })
        );
    }

    #[test]
    fn numbers_are_written_as_python_writes_them_without_a_point_zero() {
        for (value, expected) in [
            (3.0, "3"),
            (0.25, "0.25"),
            (-0.0, "0"),
            (-7.5, "-7.5"),
            (1.0 / 3.0, "0.3333333333333333"),
            (0.1 + 0.2, "0.30000000000000004"),
            (0.0001, "0.0001"),
            (0.000_015, "1.5e-05"),
            (1e15, "1000000000000000"),
            (1e16, "1e+16"),
            (123_456_789_012_345_680.0, "1.2345678901234568e+17"),
            (-1e300, "-1e+300"),
            (f64::MAX, "1.7976931348623157e+308"),
        ] {
            assert_eq!(number(value).to_string(), expected);
        }
    }

    #[test]
    fn values_written_as_strings() {
        assert_eq!(number(2.5).written(), string("2.5"));
        assert_eq!(Value::Boolean(true).written(), string("true"));
        assert_eq!(Value::Boolean(false).written(), string("false"));
        assert_eq!(string("hi").written(), string("hi"));
        assert_eq!(string("Hi").to_string(), "Hi");
    }

    #[test]
    fn format_rounds_the_number_as_it_is_written() {
        for (value, places, expected) in [
            (3.149_59, 2.0, "3.15"),
            (2.675, 2.0, "2.68"),
            (2.5, 0.0, "3"),
            (-2.5, 0.0, "-3"),
            (9.995, 2.0, "10.00"),
            (99.96, 1.0, "100.0"),
            (0.1 + 0.2, 2.0, "0.30"),
            (7.0, 3.0, "7.000"),
            (0.000_015, 5.0, "0.00002"),
            (-0.001, 2.0, "0.00"),
            (-0.006, 2.0, "-0.01"),
            (0.0, 0.0, "0"),
            (1.25, 1.4, "1.3"),
            (1.25, -3.0, "1"),
            (1.0 / 3.0, 50.0, "0.3333333333"),
            (1e20, 1.0, "100000000000000000000.0"),
        ] {
            assert_eq!(
                number(value).formatted(&number(places)),
                string(expected),
                "{value} to {places}"
            );
        }
    }

    #[test]
    fn values_of_the_same_type_compare() {
        assert_eq!(number(10.0).compare(&number(9.0)), Some(Ordering::Greater));
        assert_eq!(
            string("apple").compare(&string("banana")),
            Some(Ordering::Less)
        );
        assert_eq!(string("10").compare(&string("9")), Some(Ordering::Less));
        assert_eq!(string("Yes").compare(&string("yes")), Some(Ordering::Less));
        assert_eq!(string("yes").compare(&string("yes")), Some(Ordering::Equal));
        assert_eq!(
            Value::Boolean(false).compare(&Value::Boolean(true)),
            Some(Ordering::Less)
        );
        assert_eq!(number(5.0).compare(&string("5")), None);
        assert_eq!(string("true").compare(&Value::Boolean(true)), None);
    }

    #[test]
    fn values_of_different_types_dont_compare() {
        let one_of_each = [
            number(1.0),
            string("1"),
            Value::Boolean(true),
            Value::List(List::empty(Item::Number)),
        ];
        // Naming every type here means a new one needs a value above.
        let place_of = |value: &Value| match value.kind() {
            Type::Number => 0,
            Type::String => 1,
            Type::Boolean => 2,
            Type::List(_) => 3,
        };
        assert_eq!(one_of_each.each_ref().map(place_of), [0, 1, 2, 3]);
        for (place, left) in one_of_each.iter().enumerate() {
            for (other, right) in one_of_each.iter().enumerate() {
                let compared = left.compare(right);
                if place == other {
                    assert_eq!(compared, Some(Ordering::Equal), "{left:?}");
                } else {
                    assert_eq!(compared, None, "{left:?} and {right:?}");
                }
            }
        }
    }
}
