//! The I2C bus, and the analog sockets that are read over it.

use std::fmt;

use zonk_board::HIGHEST_LEVEL;
use zonk_board::{HardwareError, SocketId, SocketKind};

use crate::hardware::I2cBus;

const ANALOG_CHIPS: [I2cAddress; 2] = [I2cAddress::new(0x04), I2cAddress::new(0x08)];
const FIRST_RAW_REGISTER: u8 = 0x10;
const FULL_SCALE: f64 = 4_095.0;
/// A healthy bus answers "nobody here" at once. This many timeouts mean it is stuck.
const TIMEOUTS_ALLOWED: u32 = 2;

/// Where a chip answers on the I2C bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct I2cAddress(u16);

impl I2cAddress {
    /// The lowest and highest addresses a chip can have.
    const RANGE: std::ops::RangeInclusive<u16> = 0x03..=0x77;

    /// The address with this number.
    #[must_use]
    pub const fn new(address: u16) -> Self {
        Self(address)
    }

    /// Its number.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Written the usual way, such as `0x3e`.
impl fmt::Display for I2cAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:#04x}", self.0)
    }
}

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

/// `UnknownSocket` for a socket that isn't analog.
impl TryFrom<SocketId> for AnalogSocket {
    type Error = HardwareError;

    fn try_from(id: SocketId) -> Result<Self, HardwareError> {
        match id.kind() {
            SocketKind::Analog => Self::ALL.get(usize::from(id.index())).copied(),
            SocketKind::Digital | SocketKind::I2c | SocketKind::Pwm => None,
        }
        .ok_or_else(|| HardwareError::UnknownSocket {
            name: id.to_string(),
        })
    }
}

/// What came back when something on the bus was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Answer {
    Value(u16),
    /// No chip at the address answered.
    Nobody,
    TimedOut,
    /// The bus failed in another way, with what the system said. It may be a wiring fault, so
    /// the log notes it, but whoever asked treats the chip as not there.
    Fault(String),
}

/// A way to ask. `BusUnavailable` if the bus is off.
pub(crate) trait I2c: fmt::Debug + Send {
    fn read_byte(&mut self, address: I2cAddress) -> Result<Answer, HardwareError>;
    fn read_word(&mut self, address: I2cAddress, register: u8) -> Result<Answer, HardwareError>;
    /// Sends bytes to an address. `Value(0)` if it took them.
    fn write(&mut self, address: I2cAddress, bytes: &[u8]) -> Result<Answer, HardwareError>;
}

/// The Pi's I2C bus.
#[derive(Debug)]
pub struct Bus {
    i2c: Box<dyn I2c>,
    /// The fault the log last noted, so one that keeps happening is noted once.
    fault: Option<String>,
}

impl Default for Bus {
    fn default() -> Self {
        Self::new(Box::new(I2cBus))
    }
}

impl Bus {
    fn new(i2c: Box<dyn I2c>) -> Self {
        Self { i2c, fault: None }
    }

    /// Notes a fault in the log, once until a chip answers again, and gives the answer back.
    fn heard(&mut self, address: I2cAddress, answer: Answer) -> Answer {
        match &answer {
            Answer::Fault(detail) if self.fault.as_ref() != Some(detail) => {
                tracing::warn!(
                    %address,
                    %detail,
                    "the I2C bus failed, so the chip counts as not there"
                );
                self.fault = Some(detail.clone());
            }
            Answer::Value(_) => self.fault = None,
            Answer::Fault(_) | Answer::Nobody | Answer::TimedOut => {}
        }
        answer
    }

    /// Addresses that answer. `BusUnavailable` if the bus is off or stuck.
    pub fn scan(&mut self) -> Result<Vec<I2cAddress>, HardwareError> {
        let mut found = Vec::new();
        let mut timeouts = 0_u32;
        for address in I2cAddress::RANGE.map(I2cAddress) {
            let answer = self.i2c.read_byte(address)?;
            match self.heard(address, answer) {
                Answer::Value(_) => {
                    found.push(address);
                    timeouts = 0;
                }
                Answer::TimedOut => timeouts = timeouts.saturating_add(1),
                Answer::Nobody | Answer::Fault(_) => timeouts = 0,
            }
            if timeouts > TIMEOUTS_ALLOWED {
                return Err(HardwareError::BusUnavailable {
                    detail: "bus stuck: requests time out".into(),
                });
            }
        }
        Ok(found)
    }

    /// A socket's level from 0 to 100.
    pub fn level(&mut self, socket: AnalogSocket) -> Result<f64, HardwareError> {
        self.channel_level(socket.channel())
    }

    /// Sends bytes to a chip. `Nobody` if no chip at that address took them.
    pub(crate) fn write(
        &mut self,
        address: I2cAddress,
        bytes: &[u8],
    ) -> Result<Answer, HardwareError> {
        let answer = self.i2c.write(address, bytes)?;
        Ok(self.heard(address, answer))
    }

    /// The level of one of the analog chip's eight channels, from 0 to 100.
    pub(crate) fn channel_level(&mut self, channel: u8) -> Result<f64, HardwareError> {
        let register = FIRST_RAW_REGISTER | (channel & 0x07);
        for address in ANALOG_CHIPS {
            let answer = self.i2c.read_word(address, register)?;
            if let Answer::Value(raw) = self.heard(address, answer) {
                return Ok(percent(raw));
            }
        }
        Err(HardwareError::BusUnavailable {
            detail: "the analog chip doesn't answer".into(),
        })
    }
}

fn percent(raw: u16) -> f64 {
    let highest = f64::from(HIGHEST_LEVEL);
    (f64::from(raw) / FULL_SCALE * highest).min(highest)
}

/// A pretend bus for tests elsewhere in this crate: the analog chip answers at 0x04 with the
/// values it is given, one for each channel.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::{Arc, Mutex};

    use zonk_util::sync::lock;

    use super::{Answer, Bus, FIRST_RAW_REGISTER, HardwareError, I2c, I2cAddress};

    #[derive(Debug, Default)]
    struct Chip {
        raw: [u16; 8],
        silent: bool,
        /// Addresses that take what is written to them.
        listening: Vec<I2cAddress>,
        written: Vec<(I2cAddress, Vec<u8>)>,
    }

    /// Copies share the same chip.
    #[derive(Debug, Clone, Default)]
    pub(crate) struct FakeBus(Arc<Mutex<Chip>>);

    impl FakeBus {
        pub(crate) fn bus(&self) -> Bus {
            Bus::new(Box::new(self.clone()))
        }

        pub(crate) fn set(&self, channel: usize, raw: u16) {
            lock(&self.0).raw[channel] = raw;
        }

        /// Makes the chip stop answering, or start again.
        pub(crate) fn silence(&self, silent: bool) {
            lock(&self.0).silent = silent;
        }

        /// Makes a chip at this address take what is written to it.
        pub(crate) fn listen(&self, address: I2cAddress) {
            let mut chip = lock(&self.0);
            chip.listening.push(address);
        }

        /// What was written to each address, oldest first, and forgets it.
        pub(crate) fn take_written(&self) -> Vec<(I2cAddress, Vec<u8>)> {
            let mut chip = lock(&self.0);
            std::mem::take(&mut chip.written)
        }
    }

    impl I2c for FakeBus {
        fn read_byte(&mut self, _: I2cAddress) -> Result<Answer, HardwareError> {
            Ok(Answer::Nobody)
        }

        fn read_word(
            &mut self,
            address: I2cAddress,
            register: u8,
        ) -> Result<Answer, HardwareError> {
            let chip = lock(&self.0);
            if address != I2cAddress::new(0x04) || chip.silent {
                return Ok(Answer::Nobody);
            }
            let channel = usize::from(register.saturating_sub(FIRST_RAW_REGISTER));
            Ok(chip
                .raw
                .get(channel)
                .map_or(Answer::Nobody, |raw| Answer::Value(*raw)))
        }

        fn write(&mut self, address: I2cAddress, bytes: &[u8]) -> Result<Answer, HardwareError> {
            let mut chip = lock(&self.0);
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
    use zonk_util::log::logged;

    use super::*;

    #[test]
    fn each_analog_socket_is_the_id_with_the_same_name() {
        for socket in AnalogSocket::ALL {
            let id: SocketId = socket.to_string().parse().unwrap();
            assert_eq!(AnalogSocket::try_from(id), Ok(socket));
        }
        for id in [SocketId::D5, SocketId::I2C, SocketId::PWM] {
            assert_eq!(
                AnalogSocket::try_from(id),
                Err(HardwareError::UnknownSocket {
                    name: id.to_string()
                })
            );
        }
    }

    /// A bus where only these addresses answer, with this value.
    #[derive(Debug)]
    struct Fake {
        answering: Vec<I2cAddress>,
        others: Answer,
        asked: u32,
    }

    impl I2c for Fake {
        fn read_byte(&mut self, address: I2cAddress) -> Result<Answer, HardwareError> {
            self.asked += 1;
            assert!(self.asked < 200);
            Ok(if self.answering.contains(&address) {
                Answer::Value(2_047)
            } else {
                self.others.clone()
            })
        }

        fn read_word(
            &mut self,
            address: I2cAddress,
            register: u8,
        ) -> Result<Answer, HardwareError> {
            assert_eq!(register, 0x14, "channel 4");
            self.read_byte(address)
        }

        fn write(&mut self, address: I2cAddress, _: &[u8]) -> Result<Answer, HardwareError> {
            self.read_byte(address)
        }
    }

    fn bus(answering: &[I2cAddress], others: Answer) -> Bus {
        let answering = answering.to_vec();
        Bus::new(Box::new(Fake {
            answering,
            others,
            asked: 0,
        }))
    }

    const fn at(address: u16) -> I2cAddress {
        I2cAddress::new(address)
    }

    #[test]
    fn an_address_is_written_in_hex() {
        assert_eq!(at(0x3E).to_string(), "0x3e");
        assert_eq!(at(0x04).to_string(), "0x04");
        assert_eq!(at(0x3E).get(), 62);
    }

    #[test]
    fn a_scan_finds_what_answers() {
        assert_eq!(
            bus(&[at(0x08), at(0x3E)], Answer::Nobody).scan(),
            Ok(vec![at(0x08), at(0x3E)])
        );
        assert_eq!(bus(&[], Answer::Nobody).scan(), Ok(vec![]));
    }

    #[test]
    fn a_stuck_bus_is_an_error() {
        let stuck = bus(&[], Answer::TimedOut).scan();
        assert!(matches!(stuck, Err(HardwareError::BusUnavailable { .. })));
    }

    #[test]
    fn the_analog_chip_can_have_either_address() {
        for address in ANALOG_CHIPS {
            let level = bus(&[address], Answer::Nobody)
                .level(AnalogSocket::A4)
                .unwrap();
            assert!((level - 49.99).abs() < 0.01);
        }
        let missing = bus(&[at(0x3E)], Answer::Nobody).level(AnalogSocket::A4);
        assert!(matches!(missing, Err(HardwareError::BusUnavailable { .. })));
    }

    #[test]
    fn a_fault_counts_as_nobody_and_is_logged_with_its_cause_once() {
        let fault = || Answer::Fault("Input/output error (os error 5)".into());
        let (scan, notes) = logged(|| bus(&[at(0x08)], fault()).scan());
        assert_eq!(scan, Ok(vec![at(0x08)]));
        assert_eq!(notes.lines().count(), 2, "{notes}");
        assert!(notes.contains("Input/output error (os error 5)"), "{notes}");
        assert!(notes.contains("the I2C bus failed"), "{notes}");

        let (level, notes) = logged(|| bus(&[], fault()).level(AnalogSocket::A4));
        assert!(matches!(level, Err(HardwareError::BusUnavailable { .. })));
        assert_eq!(notes.lines().count(), 1, "{notes}");
    }

    #[test]
    fn a_new_kind_of_fault_is_logged_too() {
        let mut bus = bus(&[], Answer::Nobody);
        let (_, notes) = logged(|| {
            for detail in ["one", "one", "two", "two", "one"] {
                bus.heard(at(0x04), Answer::Fault(detail.into()));
            }
            bus.heard(at(0x04), Answer::Nobody);
        });
        assert_eq!(notes.lines().count(), 3, "{notes}");
    }

    #[test]
    fn nobody_there_is_not_logged() {
        let (scan, notes) = logged(|| bus(&[], Answer::Nobody).scan());
        assert_eq!(scan, Ok(vec![]));
        assert_eq!(notes, "");
    }

    #[test]
    fn levels_run_from_0_to_100() {
        assert!(percent(0).abs() < f64::EPSILON);
        assert!((percent(4_095) - 100.0).abs() < f64::EPSILON);
        assert!((percent(u16::MAX) - 100.0).abs() < f64::EPSILON);
    }
}
