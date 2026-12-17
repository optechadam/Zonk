//! Random numbers for the "random number" block.

/// A small random number source (`SplitMix64`). The same seed gives the same numbers.
#[derive(Debug, Clone)]
pub(crate) struct Random(u64);

impl Random {
    pub(crate) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A number between two others. Whole if both are whole, with both ends included.
    pub(crate) fn between(&mut self, one: f64, other: f64) -> f64 {
        let (low, high) = (one.min(other), one.max(other));
        let part = self.part();
        if low.fract() == 0.0 && high.fract() == 0.0 {
            (low + (part * (high - low + 1.0)).floor()).min(high)
        } else {
            (low + part * (high - low)).min(high)
        }
    }

    /// From 0 up to, but not including, 1.
    fn part(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        bits ^= bits >> 31;
        let top = u32::try_from(bits >> 32).unwrap_or(0);
        f64::from(top) / 4_294_967_296.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many(one: f64, other: f64) -> Vec<f64> {
        let mut random = Random::new(7);
        (0..1_000).map(|_| random.between(one, other)).collect()
    }

    #[test]
    fn whole_ends_give_every_whole_number_between_them() {
        let mut seen: Vec<_> = many(3.0, 1.0).iter().map(ToString::to_string).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen, ["1", "2", "3"]);
    }

    #[test]
    fn other_ends_give_numbers_between_them() {
        let numbers = many(0.5, 1.0);
        assert!(numbers.iter().all(|number| (0.5..=1.0).contains(number)));
        assert!(
            numbers
                .iter()
                .any(|number| *number > 0.51 && *number < 0.99)
        );
    }

    #[test]
    fn the_seed_decides_the_numbers() {
        assert_eq!(many(1.0, 9.0), many(1.0, 9.0));
        let mut other = Random::new(8);
        let others: Vec<_> = (0..1_000).map(|_| other.between(1.0, 9.0)).collect();
        assert_ne!(many(1.0, 9.0), others);
    }

    #[test]
    fn the_same_number_twice_gives_that_number() {
        assert!(
            many(4.0, 4.0)
                .iter()
                .all(|number| (number - 4.0).abs() < f64::EPSILON)
        );
    }
}
