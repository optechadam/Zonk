//! A list: several values of one type, in order. A list is a value like any other, so putting
//! one in a variable or a function makes a copy, and two names never share one list.

use std::fmt;

use crate::value::{Type, Value};

/// The most items a list can have, so a loop that keeps adding can't fill the Pi's memory.
pub const MOST_ITEMS: usize = 1_000;

/// The type of a list's items. A list can't hold lists, so this has no list of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// One vector for each item type, so a list can't hold two types.
#[derive(Debug, Clone, PartialEq)]
enum Kept {
    Numbers(Vec<f64>),
    Strings(Vec<String>),
    Booleans(Vec<bool>),
}

impl List {
    /// A list with nothing in it.
    #[must_use]
    pub const fn empty(item: Item) -> Self {
        Self(match item {
            Item::Number => Kept::Numbers(Vec::new()),
            Item::String => Kept::Strings(Vec::new()),
            Item::Boolean => Kept::Booleans(Vec::new()),
        })
    }

    /// A list of these values, in order. [`Full`] if there are more than [`MOST_ITEMS`].
    pub fn of<'a>(item: Item, values: impl IntoIterator<Item = &'a Value>) -> Result<Self, Full> {
        let mut list = Self::empty(item);
        for value in values {
            list.push(value)?;
        }
        Ok(list)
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
    pub const fn len(&self) -> usize {
        match &self.0 {
            Kept::Numbers(items) => items.len(),
            Kept::Strings(items) => items.len(),
            Kept::Booleans(items) => items.len(),
        }
    }

    /// Whether it has no items.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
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

    /// Adds a value at the end. [`Full`] if the list already has [`MOST_ITEMS`]. Checking types
    /// before a project runs means the value always has the item type; one of another type counts
    /// as 0, an empty string or false, as everywhere else.
    pub fn push(&mut self, value: &Value) -> Result<(), Full> {
        if self.len() >= MOST_ITEMS {
            return Err(Full);
        }
        match &mut self.0 {
            Kept::Numbers(items) => items.push(value.as_number()),
            Kept::Strings(items) => items.push(value.as_str().to_owned()),
            Kept::Booleans(items) => items.push(value.as_boolean()),
        }
        Ok(())
    }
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
