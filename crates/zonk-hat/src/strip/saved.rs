//! What Linux had set for the PWM, its clock and pin 12, saved before a strip takes them.
//!
//! The helper also keeps it in a small file beside its socket, with the firmware's handle for the
//! DMA's memory, while a strip has the hardware. If the helper ends badly, the next one finds the
//! file and puts everything back. The file is plain text, a line for each value, between a first
//! line with its version and a last line saying it ended. Anything else, such as a file cut off
//! half way or made by another version, is refused whole.

use std::fmt::Write as _;

use super::pwm_dma::{Register, Registers};

/// The first line of the file, with its version. Change the number whenever what is in it
/// changes, so a file from another version is refused and not misread.
const FIRST_LINE: &str = "zonk-strip linux-pwm 1";
/// The last line, so a file that stops short is never taken for a whole one.
const LAST_LINE: &str = "end";

/// The registers saved, in the order they are in the file.
const REGISTERS: [Register; 7] = [
    Register::PinFunctions,
    Register::PwmControl,
    Register::PwmDma,
    Register::PwmRange,
    Register::PwmData,
    Register::ClockControl,
    Register::ClockDivisor,
];

/// What Linux had set, and the firmware's handle for the memory the DMA was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Saved {
    memory: u32,
    values: [u32; 7],
}

impl Saved {
    /// Reads what is set now, before anything is changed.
    pub(crate) fn read(registers: &dyn Registers, memory: u32) -> Self {
        Self {
            memory,
            values: REGISTERS.map(|register| registers.read(register)),
        }
    }

    /// The firmware's handle for the DMA's memory.
    pub(crate) const fn memory(&self) -> u32 {
        self.memory
    }

    /// What Linux had set in this register, or 0 for one that isn't saved.
    pub(crate) fn get(&self, register: Register) -> u32 {
        REGISTERS
            .iter()
            .zip(self.values)
            .find_map(|(&saved, value)| (saved == register).then_some(value))
            .unwrap_or_default()
    }

    /// The text of the file.
    pub(crate) fn to_text(&self) -> String {
        let mut text = format!("{FIRST_LINE}\nmemory {:#x}\n", self.memory);
        for (register, value) in REGISTERS.iter().zip(self.values) {
            // Writing to a String can't fail.
            writeln!(text, "{} {value:#010x}", name(*register)).unwrap_or_default();
        }
        text.push_str(LAST_LINE);
        text.push('\n');
        text
    }

    /// Reads the text of the file, or says for the log why it can't be trusted.
    pub(crate) fn from_text(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        match lines.next() {
            Some(FIRST_LINE) => {}
            Some(first) if first.starts_with("zonk-strip linux-pwm ") => {
                return Err(format!("it was made by another version: {first:?}"));
            }
            _ => return Err("it doesn't start as it should".into()),
        }
        let memory = value(lines.next(), "memory")?;
        let mut values = [0; 7];
        for (register, slot) in REGISTERS.iter().zip(&mut values) {
            *slot = value(lines.next(), name(*register))?;
        }
        if lines.next() != Some(LAST_LINE) || lines.next().is_some() || !text.ends_with('\n') {
            return Err("it doesn't end as it should".into());
        }
        Ok(Self { memory, values })
    }
}

/// A register's name in the file. These never change within a version of the file.
const fn name(register: Register) -> &'static str {
    match register {
        Register::PinFunctions => "pin-functions",
        Register::PwmControl => "pwm-control",
        Register::PwmDma => "pwm-dma",
        Register::PwmRange => "pwm-range",
        Register::PwmData => "pwm-data",
        Register::ClockControl => "clock-control",
        Register::ClockDivisor => "clock-divisor",
        Register::DmaStatus => "dma-status",
        Register::DmaOrders => "dma-orders",
        Register::DmaDebug => "dma-debug",
    }
}

/// The number on a line that should be `name 0x...`.
fn value(line: Option<&str>, name: &str) -> Result<u32, String> {
    let line = line.ok_or_else(|| format!("it stops before {name}"))?;
    line.strip_prefix(name)
        .and_then(|rest| rest.strip_prefix(" 0x"))
        .filter(|digits| {
            !digits.is_empty() && digits.chars().all(|digit| digit.is_ascii_hexdigit())
        })
        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
        .ok_or_else(|| format!("its line for {name} isn't right: {line:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> Saved {
        Saved {
            memory: 7,
            values: [
                0x0024_0100,
                0x81,
                0x0707,
                20_000_000,
                1_500_000,
                0x96,
                5 << 12,
            ],
        }
    }

    const TEXT: &str = "zonk-strip linux-pwm 1
memory 0x7
pin-functions 0x00240100
pwm-control 0x00000081
pwm-dma 0x00000707
pwm-range 0x01312d00
pwm-data 0x0016e360
clock-control 0x00000096
clock-divisor 0x00005000
end
";

    #[test]
    fn the_file_has_its_version_then_a_line_for_each_value_then_its_end() {
        assert_eq!(saved().to_text(), TEXT);
        assert_eq!(Saved::from_text(TEXT), Ok(saved()));
    }

    #[test]
    fn every_value_comes_back_as_it_went_in() {
        let all = Saved {
            memory: u32::MAX,
            values: [0, u32::MAX, 1, 2, 3, 4, 0xDEAD_BEEF],
        };
        assert_eq!(Saved::from_text(&all.to_text()), Ok(all.clone()));
        assert_eq!(all.memory(), u32::MAX);
        assert_eq!(all.get(Register::ClockDivisor), 0xDEAD_BEEF);
        assert_eq!(all.get(Register::PwmControl), u32::MAX);
        // The DMA's own registers are never saved.
        assert_eq!(all.get(Register::DmaStatus), 0);
    }

    #[test]
    fn a_file_cut_off_anywhere_is_refused() {
        for end in 0..TEXT.len() {
            let cut = TEXT.get(..end).unwrap();
            assert!(Saved::from_text(cut).is_err(), "{cut:?}");
        }
    }

    #[test]
    fn a_file_from_another_version_is_refused() {
        let other = TEXT.replace("linux-pwm 1", "linux-pwm 2");
        assert_eq!(
            Saved::from_text(&other),
            Err("it was made by another version: \"zonk-strip linux-pwm 2\"".into())
        );
    }

    #[test]
    fn a_damaged_file_is_refused_and_says_where() {
        for (damaged, error) in [
            ("", "it doesn't start as it should"),
            ("hello\n", "it doesn't start as it should"),
            (
                &TEXT.replace("pwm-dma 0x00000707", "pwm-dma 0x0000070g"),
                "its line for pwm-dma isn't right: \"pwm-dma 0x0000070g\"",
            ),
            (
                &TEXT.replace("pwm-dma 0x00000707", "pwm-dma 1799"),
                "its line for pwm-dma isn't right: \"pwm-dma 1799\"",
            ),
            (
                &TEXT.replace("pwm-dma 0x00000707", "pwm-dma 0x"),
                "its line for pwm-dma isn't right: \"pwm-dma 0x\"",
            ),
            (
                &TEXT.replace("pwm-dma 0x00000707", "pwm-dma 0x1ffffffff"),
                "its line for pwm-dma isn't right: \"pwm-dma 0x1ffffffff\"",
            ),
            (
                &TEXT.replace("memory 0x7", "memory 0x-7"),
                "its line for memory isn't right: \"memory 0x-7\"",
            ),
            (
                &TEXT.replace("pwm-control", "pwm-range"),
                "its line for pwm-control isn't right: \"pwm-range 0x00000081\"",
            ),
            (&format!("{TEXT}end\n"), "it doesn't end as it should"),
            (
                &TEXT.replace("end\n", "the end\n"),
                "it doesn't end as it should",
            ),
            (
                "zonk-strip linux-pwm 1\nmemory 0x7\n",
                "it stops before pin-functions",
            ),
        ] {
            assert_eq!(Saved::from_text(damaged), Err(error.into()), "{damaged:?}");
        }
    }
}
