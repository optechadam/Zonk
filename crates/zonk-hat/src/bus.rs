//! The I2C bus, and the analog sockets that are read over it.

use std::{fmt, str::FromStr};

use zonk_errors::ZonkError;

use crate::hardware::I2cBus;

const ANALOG_CHIPS: [u16; 2] = [0x04, 0x08];
const FIRST_RAW_REGISTER: u8 = 0x10;
const FULL_SCALE: f64 = 4_095.0;
/// A healthy bus answers "nobody here" at once. This many timeouts mean it is stuck.
const TIMEOUTS_ALLOWED: u32 = 2;

/// An analog socket on the Base HAT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalogSocket {
    /// Channels 0 and 1.
    A0,
    /// Channels 2 and 3.
    A2,
    /// Channels 4 and 5.
    A4,
    /// Channels 6 and 7.
    A6,
}

impl AnalogSocket {
    /// Every analog socket, in the order they are numbered.
    pub const ALL: [Self; 4] = [Self::A0, Self::A2, Self::A4, Self::A6];

    /// The chip's channel for the socket's first signal wire. The second wire is the next one.
    pub(crate) const fn channel(self) -> u8 {
        match self {
            Self::A0 => 0,
            Self::A2 => 2,
            Self::A4 => 4,
            Self::A6 => 6,
        }
    }
}

impl fmt::Display for AnalogSocket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "A{}", self.channel())
    }
}

impl FromStr for AnalogSocket {
    type Err = ZonkError;

    fn from_str(name: &str) -> Result<Self, ZonkError> {
        Self::ALL
            .into_iter()
            .find(|socket| socket.to_string().eq_ignore_ascii_case(name))
            .ok_or_else(|| ZonkError::UnknownSocket {
                name: name.to_owned(),
            })
    }
}

/// What came back when something on the bus was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Value(u16),
    Nobody,
    TimedOut,
}

/// A way to ask. `BusUnavailable` if the bus is off.
pub(crate) trait I2c: fmt::Debug + Send {
    fn read_byte(&mut self, address: u16) -> Result<Answer, ZonkError>;
    fn read_word(&mut self, address: u16, register: u8) -> Result<Answer, ZonkError>;
    /// Sends bytes to an address. `Value(0)` if it took them.
    fn write(&mut self, address: u16, bytes: &[u8]) -> Result<Answer, ZonkError>;
}

/// The Pi's I2C bus.
#[derive(Debug)]
pub struct Bus(Box<dyn I2c>);

impl Default for Bus {
    fn default() -> Self {
        Self(Box::new(I2cBus))
    }
}

impl Bus {
    /// Addresses that answer. `BusUnavailable` if the bus is off or stuck.
    pub fn scan(&mut self) -> Result<Vec<u16>, ZonkError> {
        let mut found = Vec::new();
        let mut timeouts = 0_u32;
        for address in 0x03..=0x77 {
            match self.0.read_byte(address)? {
                Answer::Value(_) => {
                    found.push(address);
                    timeouts = 0;
                }
                Answer::TimedOut => timeouts = timeouts.saturating_add(1),
                Answer::Nobody => timeouts = 0,
            }
            if timeouts > TIMEOUTS_ALLOWED {
                return Err(ZonkError::BusUnavailable {
                    detail: "bus stuck: requests time out".into(),
                });
            }
        }
        Ok(found)
    }

    /// A socket's level from 0 to 100.
    pub fn level(&mut self, socket: AnalogSocket) -> Result<f64, ZonkError> {
        self.channel_level(socket.channel())
    }

    /// Sends bytes to a chip. `Nobody` if no chip at that address took them.
    pub(crate) fn write(&mut self, address: u16, bytes: &[u8]) -> Result<Answer, ZonkError> {
        self.0.write(address, bytes)
    }

    /// The level of one of the analog chip's eight channels, from 0 to 100.
    pub(crate) fn channel_level(&mut self, channel: u8) -> Result<f64, ZonkError> {
        let register = FIRST_RAW_REGISTER | (channel & 0x07);
        for address in ANALOG_CHIPS {
            if let Answer::Value(raw) = self.0.read_word(address, register)? {
                return Ok(percent(raw));
            }
        }
        Err(ZonkError::BusUnavailable {
            detail: "the analog chip doesn't answer".into(),
        })
    }
}

fn percent(raw: u16) -> f64 {
    (f64::from(raw) / FULL_SCALE * 100.0).min(100.0)
}

/// A pretend bus for tests elsewhere in this crate: the analog chip answers at 0x04 with the
/// values it is given, one for each channel.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::{Arc, Mutex, PoisonError};

    use super::{Answer, Bus, FIRST_RAW_REGISTER, I2c, ZonkError};

    #[derive(Debug, Default)]
    struct Chip {
        raw: [u16; 8],
        silent: bool,
        /// Addresses that take what is written to them.
        listening: Vec<u16>,
        written: Vec<(u16, Vec<u8>)>,
    }

    /// Copies share the same chip.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct FakeBus(Arc<Mutex<Chip>>);

    impl FakeBus {
        pub(crate) fn bus(&self) -> Bus {
            Bus(Box::new(self.clone()))
        }

        pub(crate) fn set(&self, channel: usize, raw: u16) {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).raw[channel] = raw;
        }

        /// Makes the chip stop answering, or start again.
        pub(crate) fn silence(&self, silent: bool) {
            self.0.lock().unwrap_or_else(PoisonError::into_inner).silent = silent;
        }

        /// Makes a chip at this address take what is written to it.
        pub(crate) fn listen(&self, address: u16) {
            let mut chip = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            chip.listening.push(address);
        }

        /// What was written to each address, oldest first, and forgets it.
        pub(crate) fn take_written(&self) -> Vec<(u16, Vec<u8>)> {
            let mut chip = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut chip.written)
        }
    }

    impl I2c for FakeBus {
        fn read_byte(&mut self, _: u16) -> Result<Answer, ZonkError> {
            Ok(Answer::Nobody)
        }

        fn read_word(&mut self, address: u16, register: u8) -> Result<Answer, ZonkError> {
            let chip = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if address != 0x04 || chip.silent {
                return Ok(Answer::Nobody);
            }
            let channel = usize::from(register.saturating_sub(FIRST_RAW_REGISTER));
            Ok(chip
                .raw
                .get(channel)
                .map_or(Answer::Nobody, |raw| Answer::Value(*raw)))
        }

        fn write(&mut self, address: u16, bytes: &[u8]) -> Result<Answer, ZonkError> {
            let mut chip = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            if chip.silent || !chip.listening.contains(&address) {
                return Ok(Answer::Nobody);
            }
            chip.written.push((address, bytes.to_vec()));
            Ok(Answer::Value(0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analog_names_round_trip() {
        for socket in AnalogSocket::ALL {
            assert_eq!(socket.to_string().parse(), Ok(socket));
        }
        assert!("A1".parse::<AnalogSocket>().is_err());
    }

    /// A bus where only these addresses answer, with this value.
    #[derive(Debug)]
    struct Fake {
        answering: Vec<u16>,
        others: Answer,
        asked: u32,
    }

    impl I2c for Fake {
        fn read_byte(&mut self, address: u16) -> Result<Answer, ZonkError> {
            self.asked += 1;
            assert!(self.asked < 200);
            Ok(if self.answering.contains(&address) {
                Answer::Value(2_047)
            } else {
                self.others
            })
        }

        fn read_word(&mut self, address: u16, register: u8) -> Result<Answer, ZonkError> {
            assert_eq!(register, 0x14, "channel 4");
            self.read_byte(address)
        }

        fn write(&mut self, address: u16, _: &[u8]) -> Result<Answer, ZonkError> {
            self.read_byte(address)
        }
    }

    fn bus(answering: &[u16], others: Answer) -> Bus {
        let answering = answering.to_vec();
        Bus(Box::new(Fake {
            answering,
            others,
            asked: 0,
        }))
    }

    #[test]
    fn a_scan_finds_what_answers() {
        assert_eq!(
            bus(&[0x08, 0x3E], Answer::Nobody).scan(),
            Ok(vec![0x08, 0x3E])
        );
        assert_eq!(bus(&[], Answer::Nobody).scan(), Ok(vec![]));
    }

    #[test]
    fn a_stuck_bus_is_an_error() {
        let stuck = bus(&[], Answer::TimedOut).scan();
        assert!(matches!(stuck, Err(ZonkError::BusUnavailable { .. })));
    }

    #[test]
    fn the_analog_chip_can_have_either_address() {
        for address in ANALOG_CHIPS {
            let level = bus(&[address], Answer::Nobody)
                .level(AnalogSocket::A4)
                .unwrap();
            assert!((level - 49.99).abs() < 0.01);
        }
        let missing = bus(&[0x3E], Answer::Nobody).level(AnalogSocket::A4);
        assert!(matches!(missing, Err(ZonkError::BusUnavailable { .. })));
    }

    #[test]
    fn levels_run_from_0_to_100() {
        assert!(percent(0).abs() < f64::EPSILON);
        assert!((percent(4_095) - 100.0).abs() < f64::EPSILON);
        assert!((percent(u16::MAX) - 100.0).abs() < f64::EPSILON);
    }
}
