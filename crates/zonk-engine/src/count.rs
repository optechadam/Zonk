//! Counting: the numbers from one number to another, by a step, with the end included. The
//! numbers are worked out one at a time, so a loop can count further than a list can hold.

use crate::{
    BlockError,
    list::{Full, Item, List},
    value::Value,
};

/// A slip this small in a division is rounding, not a number that falls short of the end. It
/// lets `from 0 to 0.3 by 0.1` reach 0.3.
const ROUNDING: f64 = 1e-9;

/// The numbers from one number to another.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Count {
    from: f64,
    by: f64,
    /// How many numbers there are.
    numbers: usize,
}

impl Count {
    /// The numbers from `from` to `to`, counting by `by`. With no `by` it counts by 1, down if
    /// `from` is the greater. A `by` that points away from `to` gives no numbers. `CountByZero`
    /// if `by` is 0.
    pub(crate) fn new(from: f64, to: f64, by: Option<f64>) -> Result<Self, BlockError> {
        let by = match by {
            Some(0.0) => return Err(BlockError::CountByZero),
            Some(by) => by,
            None if from > to => -1.0,
            None => 1.0,
        };
        let steps = (to - from) / by;
        let numbers = if steps < 0.0 {
            0
        } else {
            // A count too big to hold becomes the biggest there is.
            ((steps + ROUNDING).floor() as usize).saturating_add(1)
        };
        Ok(Self { from, by, numbers })
    }

    /// Whether a `by` points away from the end, so that counting never gets there. A `by` of 0
    /// is a mistake of its own.
    #[must_use]
    pub(crate) fn wrong_way(from: f64, to: f64, by: f64) -> bool {
        (by > 0.0 && from > to) || (by < 0.0 && from < to)
    }

    /// How many numbers there are.
    #[cfg(test)]
    pub(crate) const fn len(&self) -> usize {
        self.numbers
    }

    /// The number at a place, counting from 0. Each is worked out from the start, so small
    /// errors don't add up.
    #[must_use]
    pub(crate) fn get(&self, place: usize) -> Option<f64> {
        (place < self.numbers).then(|| {
            // A place up to 2^53 is exact as an `f64`. Past that the nearest one is as close as a
            // number can be anyway.
            let steps = place as f64;
            Value::number(self.from + steps * self.by).as_number()
        })
    }

    /// The numbers as a list. [`Full`] if there are more than a list can hold.
    pub(crate) fn list(&self) -> Result<List, Full> {
        let mut list = List::empty(Item::Number);
        for place in 0..self.numbers {
            let number = self.get(place).unwrap_or_default();
            list.push(&Value::Number(number))?;
        }
        Ok(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::MOST_ITEMS;

    fn numbers(from: f64, to: f64, by: Option<f64>) -> Vec<f64> {
        let count = Count::new(from, to, by).unwrap();
        let numbers: Vec<f64> = (0..count.len())
            .filter_map(|place| count.get(place))
            .collect();
        assert_eq!(numbers.len(), count.len());
        assert_eq!(count.get(count.len()), None);
        numbers
    }

    #[test]
    fn counting_includes_the_end() {
        assert_eq!(numbers(0.0, 3.0, None), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(numbers(0.0, 19.0, None).len(), 20);
        assert_eq!(numbers(5.0, 5.0, None), [5.0]);
        assert_eq!(numbers(-2.0, 1.0, None), [-2.0, -1.0, 0.0, 1.0]);
        assert_eq!(numbers(0.5, 3.0, None), [0.5, 1.5, 2.5]);
    }

    #[test]
    fn with_no_step_it_counts_down_when_the_start_is_greater() {
        assert_eq!(numbers(3.0, 1.0, None), [3.0, 2.0, 1.0]);
        assert_eq!(numbers(10.0, 1.0, None).len(), 10);
        assert_eq!(numbers(1.0, -1.0, None), [1.0, 0.0, -1.0]);
    }

    #[test]
    fn a_step_stops_at_the_last_number_that_doesnt_pass_the_end() {
        assert_eq!(
            numbers(0.0, 10.0, Some(2.0)),
            [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]
        );
        assert_eq!(numbers(0.0, 9.0, Some(2.0)), [0.0, 2.0, 4.0, 6.0, 8.0]);
        assert_eq!(numbers(10.0, 0.0, Some(-5.0)), [10.0, 5.0, 0.0]);
        assert_eq!(numbers(10.0, 1.0, Some(-4.0)), [10.0, 6.0, 2.0]);
        assert_eq!(numbers(0.0, 1.0, Some(5.0)), [0.0]);
        assert_eq!(numbers(3.0, 3.0, Some(-7.0)), [3.0]);
    }

    #[test]
    fn a_step_can_be_a_fraction_and_still_reaches_the_end() {
        assert_eq!(numbers(0.0, 1.0, Some(0.25)), [0.0, 0.25, 0.5, 0.75, 1.0]);
        let tenths = numbers(0.0, 0.3, Some(0.1));
        assert_eq!(tenths.len(), 4, "{tenths:?}");
        assert!((tenths[3] - 0.3).abs() < 1e-12);
        assert_eq!(numbers(1.0, 0.0, Some(-0.5)), [1.0, 0.5, 0.0]);
        // Each number comes from the start, so the thousandth is as exact as the first.
        let many = numbers(0.0, 100.0, Some(0.1));
        assert_eq!(many.len(), 1_001);
        assert_eq!(many[1_000], 100.0);
    }

    #[test]
    fn a_step_that_points_away_from_the_end_gives_no_numbers() {
        assert!(numbers(0.0, 10.0, Some(-1.0)).is_empty());
        assert!(numbers(10.0, 0.0, Some(1.0)).is_empty());
        assert!(Count::wrong_way(0.0, 10.0, -1.0));
        assert!(Count::wrong_way(10.0, 0.0, 0.5));
        for (from, to, by) in [
            (0.0, 10.0, 1.0),
            (10.0, 0.0, -1.0),
            (3.0, 3.0, 1.0),
            (3.0, 3.0, -1.0),
        ] {
            assert!(!Count::wrong_way(from, to, by), "{from} {to} {by}");
        }
    }

    #[test]
    fn counting_by_zero_is_a_mistake() {
        for zero in [0.0, -0.0] {
            assert_eq!(
                Count::new(0.0, 10.0, Some(zero)),
                Err(BlockError::CountByZero)
            );
            assert_eq!(
                Count::new(3.0, 3.0, Some(zero)),
                Err(BlockError::CountByZero)
            );
        }
    }

    #[test]
    fn the_numbers_make_a_list_if_there_is_room_for_them() {
        let list = Count::new(1.0, 3.0, None).unwrap().list().unwrap();
        assert_eq!(list.to_string(), "[1, 2, 3]");
        let empty = Count::new(1.0, 3.0, Some(-1.0)).unwrap().list().unwrap();
        assert_eq!(empty, List::empty(Item::Number));
        let full = Count::new(1.0, 1_000.0, None).unwrap();
        assert_eq!(full.list().map(|list| list.len()), Ok(MOST_ITEMS));
        assert_eq!(Count::new(0.0, 1_000.0, None).unwrap().list(), Err(Full));
    }

    #[test]
    fn a_count_too_long_to_hold_is_still_a_count() {
        let huge = Count::new(0.0, f64::MAX, Some(1e-300)).unwrap();
        assert_eq!(huge.len(), usize::MAX);
        assert_eq!(huge.get(0), Some(0.0));
        assert_eq!(huge.list(), Err(Full));
        let far = Count::new(0.0, 5_000.0, None).unwrap();
        assert_eq!((far.len(), far.get(5_000)), (5_001, Some(5_000.0)));
    }

    #[test]
    fn a_count_keeps_going_past_the_biggest_u32() {
        let up = Count::new(0.0, 1e10, None).unwrap();
        assert_eq!(up.get(4_294_967_295), Some(4_294_967_295.0));
        assert_eq!(up.get(4_294_967_296), Some(4_294_967_296.0));
        assert_eq!(up.get(5_000_000_000), Some(5_000_000_000.0));
        let down = Count::new(0.0, -1e10, None).unwrap();
        assert_eq!(down.get(4_294_967_296), Some(-4_294_967_296.0));
        assert_eq!(down.get(5_000_000_000), Some(-5_000_000_000.0));
        let halves = Count::new(0.0, 1e10, Some(0.5)).unwrap();
        assert_eq!(halves.get(4_294_967_296), Some(2_147_483_648.0));
        assert_eq!(halves.get(5_000_000_001), Some(2_500_000_000.5));
        let halves_down = Count::new(1.0, -1e10, Some(-0.5)).unwrap();
        assert_eq!(halves_down.get(5_000_000_001), Some(-2_499_999_999.5));
    }

    #[test]
    fn a_count_past_the_exact_numbers_stays_close() {
        let place = (1_usize << 53) + 1;
        let far = Count::new(0.0, f64::MAX, None).unwrap();
        let number = far.get(place).unwrap();
        assert!((number - 9_007_199_254_740_992.0).abs() <= 2.0, "{number}");
        assert!(far.get(place.saturating_mul(4)).unwrap() > number);
    }
}
