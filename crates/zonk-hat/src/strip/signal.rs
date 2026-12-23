//! The signal a strip's LEDs read, as the bits the Pi's PWM sends, and the chip that sends it.
//!
//! WS2813 LEDs read one wire at 800,000 bits a second. A bit is a high pulse, then low: short for
//! a 0, long for a 1. The PWM sends three of its own bits for each: 100 for a 0 and 110 for a 1.
//! Each LED takes 24 bits, green then red then blue, highest bit first, and passes the rest on.
//! Once the line stays low long enough, every LED shows what it took.

use zonk_board::Rgb;

/// How fast the LEDs read bits.
const LED_HZ: u32 = 800_000;
/// The PWM's bits for each of the LEDs' bits.
const SYMBOLS_PER_BIT: u32 = 3;
const ZERO: u32 = 0b100;
const ONE: u32 = 0b110;
/// How long the line stays low after the colors. A WS2813 needs 300 microseconds.
const LATCH_MICROS: u64 = 320;
/// The PWM sends 32 bits at a time, highest first.
const WORD_BITS: u32 = 32;

/// The Pi's chip, as far as the PWM and DMA care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chip {
    /// Where its peripherals are in the Pi's memory.
    pub(crate) peripherals: u64,
    /// The crystal the PWM's clock runs from.
    pub(crate) oscillator_hz: u32,
    /// How the firmware should hand out memory the DMA reads, so the processor's cache doesn't
    /// keep the colors from it.
    pub(crate) memory_flags: u32,
}

impl Chip {
    /// The Pi 4's BCM2711.
    pub(crate) const PI_4: Self = Self {
        peripherals: 0xFE00_0000,
        oscillator_hz: 54_000_000,
        memory_flags: 0x4,
    };
    /// The Pi 2 and 3's BCM2836 and BCM2837.
    pub(crate) const PI_3: Self = Self {
        peripherals: 0x3F00_0000,
        oscillator_hz: 19_200_000,
        memory_flags: 0x4,
    };
    /// The first Pi's and the Zero's BCM2835.
    pub(crate) const PI_1: Self = Self {
        peripherals: 0x2000_0000,
        oscillator_hz: 19_200_000,
        memory_flags: 0xC,
    };

    /// The chip, from the device tree's `soc/ranges` and `compatible`.
    pub(crate) fn find(ranges: &[u8], compatible: &[u8]) -> Result<Self, String> {
        let names = String::from_utf8_lossy(compatible);
        if names.split('\0').any(|name| name == "brcm,bcm2712") {
            return Err("a Pi 5's pins are on another chip, which this driver can't time".into());
        }
        let (cells, _) = ranges.as_chunks::<4>();
        let cells: Vec<u32> = cells.iter().map(|cell| u32::from_be_bytes(*cell)).collect();
        // The address the Pi sees comes after the peripherals' own. It's one cell, or two when
        // the Pi has 64-bit addresses, as a Pi 4 does, and then the first of them is 0.
        let peripherals = match cells.as_slice() {
            [_, 0, low, ..] => Some(*low),
            [_, address, ..] => Some(*address),
            _ => None,
        };
        [Self::PI_4, Self::PI_3, Self::PI_1]
            .into_iter()
            .find(|chip| peripherals.map(u64::from) == Some(chip.peripherals))
            .ok_or_else(|| {
                format!("the peripherals at {peripherals:x?} aren't on a chip this driver knows")
            })
    }

    /// What the oscillator is divided by for the PWM's clock: as close to three bits for each of
    /// the LEDs' bits as a whole number gets, rounding up the speed.
    pub(crate) const fn divisor(self) -> u32 {
        self.oscillator_hz / (LED_HZ * SYMBOLS_PER_BIT)
    }

    /// How many bits a second the PWM sends.
    pub(crate) const fn pwm_hz(self) -> u32 {
        self.oscillator_hz / self.divisor()
    }
}

/// The words the PWM sends for these colors, the first color for the first LED, with the low time
/// at the end.
pub(crate) fn words(colors: &[Rgb], pwm_hz: u32) -> Vec<u32> {
    let mut bits = Bits::default();
    for color in colors {
        for part in [color.green, color.red, color.blue] {
            for place in (0..8).rev() {
                let symbol = if part >> place & 1 == 1 { ONE } else { ZERO };
                bits.push(symbol, SYMBOLS_PER_BIT);
            }
        }
    }
    let mut words = bits.into_words();
    let low_bits = u64::from(pwm_hz) * LATCH_MICROS / 1_000_000;
    let low_words = low_bits.div_ceil(u64::from(WORD_BITS));
    words.extend((0..low_words).map(|_| 0));
    words
}

/// Bits put into words, highest first.
#[derive(Debug, Default)]
struct Bits {
    words: Vec<u32>,
    filling: u32,
    filled: u32,
}

impl Bits {
    /// Adds the lowest `count` bits of `bits`, highest first.
    fn push(&mut self, bits: u32, count: u32) {
        for place in (0..count).rev() {
            let bit = bits >> place & 1;
            self.filling |= bit << (WORD_BITS - 1 - self.filled);
            self.filled += 1;
            if self.filled == WORD_BITS {
                self.words.push(self.filling);
                self.filling = 0;
                self.filled = 0;
            }
        }
    }

    /// The words, the last filled out with low bits.
    fn into_words(mut self) -> Vec<u32> {
        if self.filled > 0 {
            self.words.push(self.filling);
        }
        self.words
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PI_4_RANGES: [u32; 8] = [
        0x7E00_0000,
        0,
        0xFE00_0000,
        0x0180_0000,
        0x7C00_0000,
        0,
        0xFC00_0000,
        0x0200_0000,
    ];
    const PI_3_RANGES: [u32; 6] = [
        0x7E00_0000,
        0x3F00_0000,
        0x0100_0000,
        0x4000_0000,
        0x4000_0000,
        0x1000,
    ];

    fn bytes(cells: &[u32]) -> Vec<u8> {
        cells.iter().flat_map(|cell| cell.to_be_bytes()).collect()
    }

    #[test]
    fn the_chip_is_found_from_where_the_device_tree_puts_its_peripherals() {
        let pi_4 = b"raspberrypi,4-model-b\0brcm,bcm2711\0";
        assert_eq!(Chip::find(&bytes(&PI_4_RANGES), pi_4), Ok(Chip::PI_4));
        let pi_3 = b"raspberrypi,3-model-b\0brcm,bcm2837\0";
        assert_eq!(Chip::find(&bytes(&PI_3_RANGES), pi_3), Ok(Chip::PI_3));
        let zero = bytes(&[0x7E00_0000, 0x2000_0000, 0x0100_0000]);
        assert_eq!(Chip::find(&zero, b""), Ok(Chip::PI_1));
    }

    #[test]
    fn a_pi_5_or_a_chip_it_doesn_t_know_is_refused_saying_why() {
        let pi_5 = Chip::find(
            &bytes(&[0x7C00_0000, 0x10, 0x7C00_0000, 0x0400_0000]),
            b"raspberrypi,5-model-b\0brcm,bcm2712\0",
        );
        assert!(pi_5.unwrap_err().contains("Pi 5"));
        let other = Chip::find(&bytes(&[0x7E00_0000, 0x1234_0000, 0x10]), b"");
        assert_eq!(
            other,
            Err("the peripherals at Some(12340000) aren't on a chip this driver knows".into())
        );
        let short = Chip::find(&[0x7E, 0, 0], b"");
        assert!(short.unwrap_err().contains("None"));
    }

    #[test]
    fn each_chip_times_its_bits_as_a_ws2813_needs_them() {
        for chip in [Chip::PI_4, Chip::PI_3, Chip::PI_1] {
            let symbol_ns = 1e9 / f64::from(chip.pwm_hz());
            // A 0 is high for one symbol, a 1 for two; each bit is three.
            assert!(
                (300.0..=450.0).contains(&symbol_ns),
                "{chip:?}: {symbol_ns}"
            );
            assert!((750.0..=1000.0).contains(&(2.0 * symbol_ns)), "{chip:?}");
            assert!((1100.0..=1400.0).contains(&(3.0 * symbol_ns)), "{chip:?}");
        }
        assert_eq!(Chip::PI_4.divisor(), 22);
        assert_eq!(Chip::PI_3.divisor(), 8);
    }

    #[test]
    fn each_led_takes_green_red_and_blue_as_three_pwm_bits_for_each_of_its_bits() {
        let words = words(&[Rgb::new(0, 255, 0)], 2_400_000);
        // Green 255 is eight 110s, then red 0 starts with 100s.
        assert_eq!(words.first(), Some(&0xDB6D_B692));
        // 72 bits: the third word holds the last eight, filled out with low bits.
        assert_eq!(words.get(1), Some(&0x4924_9249));
        assert_eq!(words.get(2), Some(&0x2400_0000));
    }

    #[test]
    fn the_highest_bit_of_each_color_goes_first() {
        let words = words(&[Rgb::new(0, 0x80, 0)], 2_400_000);
        // Green 1000 0000: a 110, then seven 100s.
        assert_eq!(
            words.first().map(|word| word >> 8),
            Some(0b110_100_100_100_100_100_100_100)
        );
    }

    #[test]
    fn the_line_stays_low_long_enough_after_the_colors_for_the_leds_to_show_them() {
        let pwm_hz = Chip::PI_4.pwm_hz();
        let none = words(&[], pwm_hz);
        assert!(none.iter().all(|word| *word == 0));
        let low_micros = (none.len() * 32) as f64 * 1e6 / f64::from(pwm_hz);
        assert!((300.0..340.0).contains(&low_micros), "{low_micros}");
        let one = words(&[Rgb::new(1, 2, 3)], pwm_hz);
        assert_eq!(one.len(), none.len() + 3);
        assert!(one.iter().skip(3).all(|word| *word == 0));
    }

    #[test]
    fn the_most_leds_a_strip_can_have_fit_in_a_page_with_room_for_the_dma_s_orders() {
        let words = words(&[Rgb::new(255, 255, 255); 255], Chip::PI_4.pwm_hz());
        assert_eq!(words.len(), 255 * 72 / 32 + 1 + 25);
        assert!(8 + words.len() <= 4096 / 4);
    }
}
