//! A list: several values of one type, in order. A list is a value like any other, so putting
//! one in a variable or a function makes a copy, and two names never share one list.
//!
//! A copy shares its items with the list it came from until one of the two changes, so reading
//! a list variable doesn't copy every item. Changing a list whose items are shared gives it its
//! own items first.

use std::{fmt, sync::Arc};

use crate::value::{Type, Value};

/// The most items a list can have, so a loop that keeps adding can't fill the Pi's memory.
pub const MOST_ITEMS: usize = 1_000;

/// The type of a list's items. A list can't hold lists, so this has no list of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    /// Numbers.
    Number,
    /// Strings.
    String,
    /// Booleans.
    Boolean,
}

impl Item {
    /// Every type a list's items can have.
    pub const ALL: [Self; 3] = [Self::Number, Self::String, Self::Boolean];

    /// The type of one item.
    #[must_use]
    pub const fn kind(self) -> Type {
        match self {
            Self::Number => Type::Number,
            Self::String => Type::String,
            Self::Boolean => Type::Boolean,
        }
    }

    /// The item type for values of this type. `None` for a list, which can't be an item.
    #[must_use]
    pub const fn of(kind: Type) -> Option<Self> {
        match kind {
            Type::Number => Some(Self::Number),
            Type::String => Some(Self::String),
            Type::Boolean => Some(Self::Boolean),
            Type::List(_) => None,
        }
    }
}

/// A list that already has [`MOST_ITEMS`] items was given one more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

/// Why a list has no item at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// The position isn't one of 0, 1, 2 and so on.
    NotWhole,
    /// The list is shorter than that.
    PastEnd,
}

/// A list's items, borrowed, for code that needs them by type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Items<'a> {
    /// The items of a list of numbers.
    Numbers(&'a [f64]),
    /// The items of a list of strings.
    Strings(&'a [String]),
    /// The items of a list of booleans.
    Booleans(&'a [bool]),
}

/// A list. Every item has the list's item type, and there are never more than [`MOST_ITEMS`].
#[derive(Debug, Clone, PartialEq)]
pub struct List(Kept);

/// One vector for each item type, so a list can't hold two types. Copies share the vector until
/// one changes it.
#[derive(Debug, Clone, PartialEq)]
enum Kept {
    Numbers(Arc<Vec<f64>>),
    Strings(Arc<Vec<String>>),
    Booleans(Arc<Vec<bool>>),
}

impl List {
    /// A list with nothing in it.
    #[must_use]
    pub fn empty(item: Item) -> Self {
        match item {
            Item::Number => Self(Kept::Numbers(Arc::new(Vec::new()))),
            Item::String => Self(Kept::Strings(Arc::new(Vec::new()))),
            Item::Boolean => Self(Kept::Booleans(Arc::new(Vec::new()))),
        }
    }

    /// A list of these values, in order. [`Full`] if there are more than [`MOST_ITEMS`].
    pub fn of<'a>(item: Item, values: impl IntoIterator<Item = &'a Value>) -> Result<Self, Full> {
        let mut list = Self::empty(item);
        for value in values {
            list.push(value)?;
        }
        Ok(list)
    }

    /// A list of these strings, in order. [`Full`] if there are more than [`MOST_ITEMS`].
    pub fn strings(items: impl IntoIterator<Item = String>) -> Result<Self, Full> {
        let mut kept = Vec::new();
        for item in items {
            if kept.len() >= MOST_ITEMS {
                return Err(Full);
            }
            kept.push(item);
        }
        Ok(Self(Kept::Strings(Arc::new(kept))))
    }

    /// The type of its items.
    #[must_use]
    pub const fn item(&self) -> Item {
        match self.0 {
            Kept::Numbers(_) => Item::Number,
            Kept::Strings(_) => Item::String,
            Kept::Booleans(_) => Item::Boolean,
        }
    }

    /// How many items it has.
    #[must_use]
    pub fn len(&self) -> usize {
        match &self.0 {
            Kept::Numbers(items) => items.len(),
            Kept::Strings(items) => items.len(),
            Kept::Booleans(items) => items.len(),
        }
    }

    /// Whether it has no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Its items, by type.
    #[must_use]
    pub fn items(&self) -> Items<'_> {
        match &self.0 {
            Kept::Numbers(items) => Items::Numbers(items),
            Kept::Strings(items) => Items::Strings(items),
            Kept::Booleans(items) => Items::Booleans(items),
        }
    }

    /// The item at a position, counting from 0. `None` past the end.
    #[must_use]
    pub fn get(&self, position: usize) -> Option<Value> {
        match &self.0 {
            Kept::Numbers(items) => items.get(position).copied().map(Value::Number),
            Kept::Strings(items) => items.get(position).cloned().map(Value::String),
            Kept::Booleans(items) => items.get(position).copied().map(Value::Boolean),
        }
    }

    /// Where the item at a position is, counting from 0. [`Missing`] if the position isn't a
    /// whole number from 0, or the list is shorter than that.
    pub fn place(&self, position: f64) -> Result<usize, Missing> {
        let place = whole(position).ok_or(Missing::NotWhole)?;
        if place < self.len() {
            Ok(place)
        } else {
            Err(Missing::PastEnd)
        }
    }

    /// Puts a value in place of the item at a position. False if there is no such item.
    pub fn set(&mut self, position: usize, value: &Value) -> bool {
        match &mut self.0 {
            Kept::Numbers(items) => Arc::make_mut(items)
                .get_mut(position)
                .map(|item| *item = value.as_number()),
            Kept::Strings(items) => Arc::make_mut(items)
                .get_mut(position)
                .map(|item| value.as_str().clone_into(item)),
            Kept::Booleans(items) => Arc::make_mut(items)
                .get_mut(position)
                .map(|item| *item = value.as_boolean()),
        }
        .is_some()
    }

    /// Takes out the item at a position, and moves the ones after it down. False if there is no
    /// such item.
    pub fn remove(&mut self, position: usize) -> bool {
        if position >= self.len() {
            return false;
        }
        match &mut self.0 {
            Kept::Numbers(items) => drop(Arc::make_mut(items).remove(position)),
            Kept::Strings(items) => drop(Arc::make_mut(items).remove(position)),
            Kept::Booleans(items) => drop(Arc::make_mut(items).remove(position)),
        }
        true
    }

    /// Takes out every item.
    pub fn clear(&mut self) {
        match &mut self.0 {
            Kept::Numbers(items) => Arc::make_mut(items).clear(),
            Kept::Strings(items) => Arc::make_mut(items).clear(),
            Kept::Booleans(items) => Arc::make_mut(items).clear(),
        }
    }

    /// Whether one of its items is equal to this value. Capitals count.
    #[must_use]
    pub fn contains(&self, value: &Value) -> bool {
        (0..self.len()).any(|position| self.get(position).as_ref() == Some(value))
    }

    /// Where the first item equal to this value is, counting from 0.
    #[must_use]
    pub fn position(&self, value: &Value) -> Option<usize> {
        (0..self.len()).find(|&position| self.get(position).as_ref() == Some(value))
    }

    /// Where a new item can go, counting from 0: at any item, or just past the last one.
    /// [`Missing`] if the position isn't a whole number from 0, or is further than that.
    pub fn gap(&self, position: f64) -> Result<usize, Missing> {
        let place = whole(position).ok_or(Missing::NotWhole)?;
        if place <= self.len() {
            Ok(place)
        } else {
            Err(Missing::PastEnd)
        }
    }

    /// Puts a value in at a position, and moves the items from there on up by one. A position
    /// past the end adds at the end. [`Full`] if the list already has [`MOST_ITEMS`].
    pub fn insert(&mut self, position: usize, value: &Value) -> Result<(), Full> {
        if self.len() >= MOST_ITEMS {
            return Err(Full);
        }
        let position = position.min(self.len());
        match &mut self.0 {
            Kept::Numbers(items) => Arc::make_mut(items).insert(position, value.as_number()),
            Kept::Strings(items) => {
                Arc::make_mut(items).insert(position, value.as_str().to_owned());
            }
            Kept::Booleans(items) => Arc::make_mut(items).insert(position, value.as_boolean()),
        }
        Ok(())
    }

    /// Takes out every item equal to this value.
    pub fn remove_all(&mut self, value: &Value) {
        // A value of another type is never equal to an item.
        match &mut self.0 {
            Kept::Numbers(items) => {
                Arc::make_mut(items).retain(|item| Value::Number(*item) != *value);
            }
            Kept::Strings(items) => Arc::make_mut(items)
                .retain(|item| !matches!(value, Value::String(gone) if gone == item)),
            Kept::Booleans(items) => {
                Arc::make_mut(items).retain(|item| Value::Boolean(*item) != *value);
            }
        }
    }

    /// A new list: this one's items, then another's. [`Full`] if that is more than
    /// [`MOST_ITEMS`]. Another list of a different item type adds nothing.
    pub fn joined(&self, other: &Self) -> Result<Self, Full> {
        if self.len().saturating_add(other.len()) > MOST_ITEMS {
            return Err(Full);
        }
        let mut joined = self.clone();
        match (&mut joined.0, &other.0) {
            (Kept::Numbers(items), Kept::Numbers(more)) => Arc::make_mut(items).extend(more.iter()),
            (Kept::Strings(items), Kept::Strings(more)) => {
                Arc::make_mut(items).extend(more.iter().cloned());
            }
            (Kept::Booleans(items), Kept::Booleans(more)) => {
                Arc::make_mut(items).extend(more.iter());
            }
            (Kept::Numbers(_), Kept::Strings(_) | Kept::Booleans(_))
            | (Kept::Strings(_), Kept::Numbers(_) | Kept::Booleans(_))
            | (Kept::Booleans(_), Kept::Numbers(_) | Kept::Strings(_)) => {}
        }
        Ok(joined)
    }

    /// Adds a value at the end. [`Full`] if the list already has [`MOST_ITEMS`]. Checking types
    /// before a project runs means the value always has the item type; one of another type counts
    /// as 0, an empty string or false, as everywhere else.
    pub fn push(&mut self, value: &Value) -> Result<(), Full> {
        if self.len() >= MOST_ITEMS {
            return Err(Full);
        }
        match &mut self.0 {
            Kept::Numbers(items) => Arc::make_mut(items).push(value.as_number()),
            Kept::Strings(items) => Arc::make_mut(items).push(value.as_str().to_owned()),
            Kept::Booleans(items) => Arc::make_mut(items).push(value.as_boolean()),
        }
        Ok(())
    }
}

/// The position as a place in a list, if it is a whole number from 0. One too big to hold
/// becomes the biggest place there is, which is past the end of any list.
pub(crate) fn whole(position: f64) -> Option<usize> {
    (position >= 0.0 && position.fract() == 0.0).then_some(position as usize)
}

/// Written as `[1, 2, 3]`, with each string in quotes so that `["1", "2"]` can be told from a
/// list of numbers.
impl fmt::Display for List {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[")?;
        for position in 0..self.len() {
            if position > 0 {
                formatter.write_str(", ")?;
            }
            match self.get(position) {
                Some(Value::String(text)) => write!(formatter, "\"{text}\"")?,
                Some(other) => write!(formatter, "{other}")?,
                None => {}
            }
        }
        formatter.write_str("]")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(items: &[f64]) -> List {
        let values: Vec<Value> = items.iter().copied().map(Value::Number).collect();
        List::of(Item::Number, &values).unwrap()
    }

    fn strings(items: &[&str]) -> List {
        let values: Vec<Value> = items
            .iter()
            .map(|&text| Value::String(text.into()))
            .collect();
        List::of(Item::String, &values).unwrap()
    }

    fn booleans(items: &[bool]) -> List {
        let values: Vec<Value> = items.iter().copied().map(Value::Boolean).collect();
        List::of(Item::Boolean, &values).unwrap()
    }

    #[test]
    fn each_item_type_makes_its_own_kind_of_list() {
        for item in Item::ALL {
            let empty = List::empty(item);
            assert_eq!(empty.item(), item);
            assert!(empty.is_empty());
            assert_eq!(empty.len(), 0);
            assert_eq!(empty.get(0), None);
            assert_eq!(Item::of(item.kind()), Some(item));
            assert_eq!(Item::of(Type::List(item)), None);
        }
    }

    #[test]
    fn a_list_keeps_its_items_in_order() {
        let list = numbers(&[3.0, 1.0, 4.0]);
        assert_eq!((list.len(), list.is_empty()), (3, false));
        assert_eq!(list.get(0), Some(Value::Number(3.0)));
        assert_eq!(list.get(2), Some(Value::Number(4.0)));
        assert_eq!(list.get(3), None);
        assert_eq!(list.items(), Items::Numbers(&[3.0, 1.0, 4.0]));
        assert_eq!(
            strings(&["R", "B"]).items(),
            Items::Strings(&["R".to_owned(), "B".to_owned()])
        );
        assert_eq!(booleans(&[true]).items(), Items::Booleans(&[true]));
        assert_eq!(strings(&["R", "B"]).get(1), Some(Value::String("B".into())));
        assert_eq!(booleans(&[true, false]).get(1), Some(Value::Boolean(false)));
    }

    #[test]
    fn a_list_is_written_in_brackets_with_strings_in_quotes() {
        assert_eq!(numbers(&[1.0, 2.5, -3.0]).to_string(), "[1, 2.5, -3]");
        assert_eq!(strings(&["R", "B"]).to_string(), r#"["R", "B"]"#);
        assert_eq!(booleans(&[true, false]).to_string(), "[true, false]");
        assert_eq!(numbers(&[7.0]).to_string(), "[7]");
        for item in Item::ALL {
            assert_eq!(List::empty(item).to_string(), "[]");
        }
    }

    #[test]
    fn two_lists_are_equal_when_every_item_is() {
        assert_eq!(numbers(&[1.0, 2.0]), numbers(&[1.0, 2.0]));
        assert_ne!(numbers(&[1.0, 2.0]), numbers(&[2.0, 1.0]));
        assert_ne!(numbers(&[1.0]), numbers(&[1.0, 1.0]));
        assert_ne!(List::empty(Item::Number), List::empty(Item::String));
    }

    #[test]
    fn a_copy_of_a_list_changes_alone() {
        let first = numbers(&[1.0]);
        let mut copy = first.clone();
        copy.push(&Value::Number(2.0)).unwrap();
        assert_eq!(first, numbers(&[1.0]));
        assert_eq!(copy, numbers(&[1.0, 2.0]));
    }

    /// Where a list's items are kept in memory, to tell a shared list from a copy.
    fn kept_at(list: &List) -> *const u8 {
        match list.items() {
            Items::Numbers(items) => items.as_ptr().cast(),
            Items::Strings(items) => items.as_ptr().cast(),
            Items::Booleans(items) => items.as_ptr().cast(),
        }
    }

    #[test]
    fn a_copy_of_a_list_shares_its_items_until_one_of_them_changes() {
        let lists = [
            numbers(&[1.0, 2.0]),
            strings(&["R", "G"]),
            booleans(&[true, false]),
        ];
        for list in lists {
            let copy = list.clone();
            assert_eq!(kept_at(&copy), kept_at(&list), "{list}");
            let changes: [fn(&mut List); 6] = [
                |list| assert!(list.set(0, &list.get(1).unwrap())),
                |list| assert!(list.remove(0)),
                List::clear,
                |list| list.insert(0, &list.get(1).unwrap()).unwrap(),
                |list| list.remove_all(&list.get(1).unwrap()),
                |list| list.push(&list.get(0).unwrap()).unwrap(),
            ];
            for change in changes {
                let mut changed = list.clone();
                change(&mut changed);
                assert_ne!(changed, list, "{list}");
                assert_eq!(list, copy, "{list}");
                assert_eq!(kept_at(&copy), kept_at(&list), "{list}");
            }
        }
    }

    #[test]
    fn a_list_holds_a_thousand_items_and_no_more() {
        let mut list = List::empty(Item::Number);
        for _ in 0..MOST_ITEMS {
            list.push(&Value::Number(1.0)).unwrap();
        }
        assert_eq!(list.len(), MOST_ITEMS);
        assert_eq!(list.push(&Value::Number(1.0)), Err(Full));
        assert_eq!(list.len(), MOST_ITEMS);
        let too_many = vec![Value::Boolean(true); MOST_ITEMS + 1];
        assert_eq!(List::of(Item::Boolean, &too_many), Err(Full));
    }

    #[test]
    fn a_position_is_a_whole_number_that_the_list_reaches() {
        let list = numbers(&[3.0, 1.0, 4.0]);
        assert_eq!(list.place(0.0), Ok(0));
        assert_eq!(list.place(2.0), Ok(2));
        assert_eq!(list.place(-0.0), Ok(0));
        for past in [3.0, 7.0, 1000.0, 1001.0, 1e300, f64::MAX] {
            assert_eq!(list.place(past), Err(Missing::PastEnd), "{past}");
        }
        for odd in [-1.0, 1.5, -0.5, f64::NAN] {
            assert_eq!(list.place(odd), Err(Missing::NotWhole), "{odd}");
        }
        let empty = List::empty(Item::String);
        assert_eq!(empty.place(0.0), Err(Missing::PastEnd));
        assert_eq!(empty.place(-1.0), Err(Missing::NotWhole));
    }

    #[test]
    fn items_are_replaced_and_taken_out_by_position() {
        let mut list = numbers(&[3.0, 1.0, 4.0]);
        assert!(list.set(1, &Value::Number(9.0)));
        assert!(!list.set(3, &Value::Number(9.0)));
        assert_eq!(list, numbers(&[3.0, 9.0, 4.0]));
        assert!(list.remove(0));
        assert!(!list.remove(2));
        assert_eq!(list, numbers(&[9.0, 4.0]));
        list.clear();
        assert_eq!(list, List::empty(Item::Number));

        let mut words = strings(&["R", "G"]);
        assert!(words.set(0, &Value::String("B".into())) && words.remove(1));
        assert!(!words.set(1, &Value::String("B".into())));
        assert_eq!(words, strings(&["B"]));
        words.clear();
        assert!(words.is_empty());

        let mut flags = booleans(&[true, false]);
        assert!(flags.set(1, &Value::Boolean(true)) && flags.remove(0));
        assert!(!flags.set(1, &Value::Boolean(true)));
        assert_eq!(flags, booleans(&[true]));
        flags.clear();
        assert!(flags.is_empty());
    }

    #[test]
    fn a_list_contains_a_value_equal_to_one_of_its_items() {
        let list = strings(&["R", "G"]);
        assert!(list.contains(&Value::String("G".into())));
        assert!(!list.contains(&Value::String("g".into())));
        assert!(!list.contains(&Value::Number(0.0)));
        assert!(numbers(&[1.0, 2.5]).contains(&Value::Number(2.5)));
        assert!(!numbers(&[]).contains(&Value::Number(0.0)));
        assert!(booleans(&[false]).contains(&Value::Boolean(false)));
    }

    #[test]
    fn a_list_is_made_from_strings_up_to_the_most_it_can_hold() {
        let made = List::strings(["R".to_owned(), "G".to_owned()]);
        assert_eq!(made, Ok(strings(&["R", "G"])));
        assert_eq!(List::strings([]), Ok(List::empty(Item::String)));
        let many = |count| List::strings(std::iter::repeat_n(String::new(), count));
        assert_eq!(many(MOST_ITEMS).map(|list| list.len()), Ok(MOST_ITEMS));
        assert_eq!(many(MOST_ITEMS + 1), Err(Full));
    }

    #[test]
    fn the_position_of_a_value_is_where_it_comes_first() {
        let list = numbers(&[3.0, 1.0, 3.0]);
        assert_eq!(list.position(&Value::Number(3.0)), Some(0));
        assert_eq!(list.position(&Value::Number(1.0)), Some(1));
        assert_eq!(list.position(&Value::Number(9.0)), None);
        assert_eq!(list.position(&Value::String("3".into())), None);
        assert_eq!(
            strings(&["R", "G"]).position(&Value::String("G".into())),
            Some(1)
        );
        assert_eq!(
            strings(&["R", "G"]).position(&Value::String("g".into())),
            None
        );
        assert_eq!(
            booleans(&[true, false]).position(&Value::Boolean(false)),
            Some(1)
        );
        assert_eq!(
            List::empty(Item::Number).position(&Value::Number(0.0)),
            None
        );
    }

    #[test]
    fn a_new_item_can_go_at_any_item_or_just_past_the_last() {
        let list = numbers(&[3.0, 1.0, 4.0]);
        assert_eq!(list.gap(0.0), Ok(0));
        assert_eq!(list.gap(3.0), Ok(3));
        for past in [4.0, 1001.0, 1e300] {
            assert_eq!(list.gap(past), Err(Missing::PastEnd), "{past}");
        }
        for odd in [-1.0, 2.5, f64::NAN] {
            assert_eq!(list.gap(odd), Err(Missing::NotWhole), "{odd}");
        }
        let empty = List::empty(Item::Boolean);
        assert_eq!(empty.gap(0.0), Ok(0));
        assert_eq!(empty.gap(1.0), Err(Missing::PastEnd));
    }

    #[test]
    fn an_inserted_item_moves_the_ones_after_it_up() {
        let mut list = numbers(&[3.0, 4.0]);
        list.insert(0, &Value::Number(1.0)).unwrap();
        list.insert(3, &Value::Number(9.0)).unwrap();
        list.insert(2, &Value::Number(5.0)).unwrap();
        assert_eq!(list, numbers(&[1.0, 3.0, 5.0, 4.0, 9.0]));
        list.insert(700, &Value::Number(7.0)).unwrap();
        assert_eq!(list.get(5), Some(Value::Number(7.0)));

        let mut words = strings(&["G"]);
        words.insert(0, &Value::String("R".into())).unwrap();
        assert_eq!(words, strings(&["R", "G"]));
        let mut flags = List::empty(Item::Boolean);
        flags.insert(0, &Value::Boolean(true)).unwrap();
        assert_eq!(flags, booleans(&[true]));

        let full = vec![Value::Number(1.0); MOST_ITEMS];
        let mut full = List::of(Item::Number, &full).unwrap();
        assert_eq!(full.insert(0, &Value::Number(2.0)), Err(Full));
        assert_eq!(full.len(), MOST_ITEMS);
    }

    #[test]
    fn removing_a_value_takes_out_every_item_equal_to_it() {
        let mut list = numbers(&[3.0, 1.0, 3.0, 4.0, 3.0]);
        list.remove_all(&Value::Number(3.0));
        assert_eq!(list, numbers(&[1.0, 4.0]));
        list.remove_all(&Value::Number(9.0));
        list.remove_all(&Value::String("1".into()));
        assert_eq!(list, numbers(&[1.0, 4.0]));

        let mut words = strings(&["R", "G", "r", "R"]);
        words.remove_all(&Value::String("R".into()));
        assert_eq!(words, strings(&["G", "r"]));
        let mut flags = booleans(&[true, false, true]);
        flags.remove_all(&Value::Boolean(true));
        assert_eq!(flags, booleans(&[false]));
        let mut empty = List::empty(Item::Number);
        empty.remove_all(&Value::Number(0.0));
        assert!(empty.is_empty());
    }

    #[test]
    fn two_lists_join_into_a_new_one_and_stay_as_they_were() {
        let (first, second) = (numbers(&[1.0, 2.0]), numbers(&[3.0]));
        assert_eq!(first.joined(&second), Ok(numbers(&[1.0, 2.0, 3.0])));
        assert_eq!(second.joined(&first), Ok(numbers(&[3.0, 1.0, 2.0])));
        assert_eq!((first.len(), second.len()), (2, 1));
        assert_eq!(first.joined(&List::empty(Item::Number)), Ok(first.clone()));
        assert_eq!(
            strings(&["R"]).joined(&strings(&["G"])),
            Ok(strings(&["R", "G"]))
        );
        assert_eq!(
            booleans(&[true]).joined(&booleans(&[false])),
            Ok(booleans(&[true, false]))
        );
        assert_eq!(first.joined(&strings(&["R"])), Ok(first.clone()));

        let half = List::of(Item::Number, &vec![Value::Number(1.0); MOST_ITEMS / 2]).unwrap();
        assert_eq!(half.joined(&half).map(|list| list.len()), Ok(MOST_ITEMS));
        assert_eq!(half.joined(&half).unwrap().joined(&second), Err(Full));
    }

    #[test]
    fn a_list_of_another_item_type_adds_nothing_whichever_is_first() {
        let one_of_each = [numbers(&[1.0]), strings(&["R"]), booleans(&[true])];
        for left in &one_of_each {
            for right in &one_of_each {
                if left != right {
                    assert_eq!(
                        left.joined(right).as_ref(),
                        Ok(left),
                        "{left:?} and {right:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_value_of_another_type_is_never_turned_into_an_item() {
        let mut list = List::empty(Item::Number);
        list.push(&Value::String("12".into())).unwrap();
        assert_eq!(list, numbers(&[0.0]));
        let mut list = List::empty(Item::String);
        list.push(&Value::Number(12.0)).unwrap();
        assert_eq!(list, strings(&[""]));
        let mut list = List::empty(Item::Boolean);
        list.push(&Value::Number(1.0)).unwrap();
        assert_eq!(list, booleans(&[false]));
    }
}
