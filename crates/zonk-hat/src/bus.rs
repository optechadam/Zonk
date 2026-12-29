//! The I2C bus, and the analog sockets that are read over it.

use std::{
    collections::{BTreeMap, btree_map::Entry},
    fmt,
};

use zonk_board::HIGHEST_LEVEL;
use zonk_board::{HardwareError, SocketId, SocketKind};

use crate::hardware::LinuxI2c;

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

impl Answer {
    /// What a failed ask means, from the system's error number if there is one, with what the
    /// system said for a fault.
    pub(crate) fn from_os(code: Option<i32>, detail: String) -> Self {
        match code {
            Some(libc::ETIMEDOUT) => Self::TimedOut,
            // No chip took the address. The Pi 4's driver says EIO; other drivers say EREMOTEIO
            // or ENXIO.
            Some(libc::EIO | libc::EREMOTEIO | libc::ENXIO) => Self::Nobody,
            Some(_) | None => Self::Fault(detail),
        }
    }
}

/// A way to ask. `BusUnavailable` if the bus is off.
pub(crate) trait I2c: fmt::Debug + Send {
    fn read_byte(&mut self, address: I2cAddress) -> Result<Answer, HardwareError>;
    fn read_word(&mut self, address: I2cAddress, register: u8) -> Result<Answer, HardwareError>;
    /// Sends bytes to an address. `Value(0)` if it took them.
    fn write(&mut self, address: I2cAddress, bytes: &[u8]) -> Result<Answer, HardwareError>;
}

/// One address on the bus, opened, so asking it needs no opening each time.
pub(crate) trait I2cDevice: fmt::Debug + Send {
    fn read_byte(&mut self) -> Answer;
    fn read_word(&mut self, register: u8) -> Answer;
    /// Sends bytes. `Value(0)` if it took them.
    fn write(&mut self, bytes: &[u8]) -> Answer;
}

/// A way to open one address on the bus. `BusUnavailable` if the bus is off.
pub(crate) trait I2cOpen: fmt::Debug + Send {
    fn open(&self, address: I2cAddress) -> Result<Box<dyn I2cDevice>, HardwareError>;
}

/// The bus, with each address that answers opened once and kept. An address where nobody
/// answered, or where the bus failed, is opened again next time, so a scan keeps only the chips
/// it found and a chip that was unplugged and plugged back in starts afresh.
#[derive(Debug)]
pub(crate) struct Kept {
    open: Box<dyn I2cOpen>,
    devices: BTreeMap<I2cAddress, Box<dyn I2cDevice>>,
}

impl Kept {
    pub(crate) fn new(open: Box<dyn I2cOpen>) -> Self {
        Self {
            open,
            devices: BTreeMap::new(),
        }
    }

    fn ask(
        &mut self,
        address: I2cAddress,
        how: impl FnOnce(&mut dyn I2cDevice) -> Answer,
    ) -> Result<Answer, HardwareError> {
        let device = match self.devices.entry(address) {
            Entry::Occupied(kept) => kept.into_mut(),
            Entry::Vacant(place) => place.insert(self.open.open(address)?),
        };
        let answer = how(device.as_mut());
        if !matches!(answer, Answer::Value(_)) {
            self.devices.remove(&address);
        }
        Ok(answer)
    }
}

impl I2c for Kept {
    fn read_byte(&mut self, address: I2cAddress) -> Result<Answer, HardwareError> {
        self.ask(address, |device| device.read_byte())
    }

    fn read_word(&mut self, address: I2cAddress, register: u8) -> Result<Answer, HardwareError> {
        self.ask(address, |device| device.read_word(register))
    }

    fn write(&mut self, address: I2cAddress, bytes: &[u8]) -> Result<Answer, HardwareError> {
        self.ask(address, |device| device.write(bytes))
    }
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
        Self::new(Box::new(Kept::new(Box::new(LinuxI2c))))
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
    use std::sync::{Arc, Mutex};

    use zonk_util::{log::logged, sync::lock};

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

    /// Opens pretend chips: each address answers what `answers` says next, or nobody, and every
    /// opening and closing is noted.
    #[derive(Debug, Clone, Default)]
    struct Opener(Arc<Mutex<Opened>>);

    #[derive(Debug, Default)]
    struct Opened {
        answers: BTreeMap<I2cAddress, Vec<Answer>>,
        log: Vec<String>,
        off: bool,
    }

    impl Opener {
        fn answers(&self, address: I2cAddress, answers: &[Answer]) {
            lock(&self.0).answers.insert(address, answers.to_vec());
        }

        fn log(&self) -> Vec<String> {
            std::mem::take(&mut lock(&self.0).log)
        }
    }

    impl I2cOpen for Opener {
        fn open(&self, address: I2cAddress) -> Result<Box<dyn I2cDevice>, HardwareError> {
            let mut opened = lock(&self.0);
            if opened.off {
                return Err(HardwareError::BusUnavailable {
                    detail: "No such file or directory (os error 2)".into(),
                });
            }
            opened.log.push(format!("open {address}"));
            Ok(Box::new(Chip(self.clone(), address)))
        }
    }

    #[derive(Debug)]
    struct Chip(Opener, I2cAddress);

    impl Chip {
        fn next(&self, asked: String) -> Answer {
            let mut opened = lock(&(self.0).0);
            opened.log.push(asked);
            let answers = opened.answers.entry(self.1).or_default();
            if answers.is_empty() {
                Answer::Nobody
            } else {
                answers.remove(0)
            }
        }
    }

    impl I2cDevice for Chip {
        fn read_byte(&mut self) -> Answer {
            self.next(format!("read {}", self.1))
        }

        fn read_word(&mut self, register: u8) -> Answer {
            self.next(format!("read {} {register:#04x}", self.1))
        }

        fn write(&mut self, bytes: &[u8]) -> Answer {
            self.next(format!("write {} {bytes:?}", self.1))
        }
    }

    impl Drop for Chip {
        fn drop(&mut self) {
            lock(&(self.0).0).log.push(format!("close {}", self.1));
        }
    }

    fn kept(opener: &Opener) -> Kept {
        Kept::new(Box::new(opener.clone()))
    }

    #[test]
    fn an_address_that_answers_is_opened_once_and_kept() {
        let opener = Opener::default();
        opener.answers(
            at(0x04),
            &[Answer::Value(1), Answer::Value(2), Answer::Value(3)],
        );
        opener.answers(at(0x3E), &[Answer::Value(0)]);
        let mut kept = kept(&opener);
        assert_eq!(kept.read_word(at(0x04), 0x10), Ok(Answer::Value(1)));
        assert_eq!(kept.read_word(at(0x04), 0x11), Ok(Answer::Value(2)));
        assert_eq!(kept.write(at(0x3E), &[0x80, 0x01]), Ok(Answer::Value(0)));
        assert_eq!(kept.read_byte(at(0x04)), Ok(Answer::Value(3)));
        assert_eq!(
            opener.log(),
            [
                "open 0x04",
                "read 0x04 0x10",
                "read 0x04 0x11",
                "open 0x3e",
                "write 0x3e [128, 1]",
                "read 0x04",
            ]
        );
        drop(kept);
        assert_eq!(opener.log(), ["close 0x04", "close 0x3e"]);
    }

    #[test]
    fn an_address_that_doesnt_answer_or_fails_is_opened_again_next_time() {
        let opener = Opener::default();
        let fault = Answer::Fault("Input/output error (os error 5)".into());
        opener.answers(
            at(0x04),
            &[fault.clone(), Answer::TimedOut, Answer::Value(7)],
        );
        let mut kept = kept(&opener);
        assert_eq!(kept.read_byte(at(0x30)), Ok(Answer::Nobody));
        assert_eq!(kept.read_byte(at(0x04)), Ok(fault));
        assert_eq!(kept.read_byte(at(0x04)), Ok(Answer::TimedOut));
        assert_eq!(kept.read_byte(at(0x04)), Ok(Answer::Value(7)));
        assert_eq!(
            opener.log(),
            [
                "open 0x30",
                "read 0x30",
                "close 0x30",
                "open 0x04",
                "read 0x04",
                "close 0x04",
                "open 0x04",
                "read 0x04",
                "close 0x04",
                "open 0x04",
                "read 0x04",
            ]
        );
    }

    #[test]
    fn a_bus_that_cant_be_opened_is_unavailable_and_opened_when_it_can_be() {
        let opener = Opener::default();
        opener.answers(at(0x04), &[Answer::Value(5)]);
        lock(&opener.0).off = true;
        let mut kept = kept(&opener);
        assert!(matches!(
            kept.read_byte(at(0x04)),
            Err(HardwareError::BusUnavailable { .. })
        ));
        lock(&opener.0).off = false;
        assert_eq!(kept.read_byte(at(0x04)), Ok(Answer::Value(5)));
        assert_eq!(opener.log(), ["open 0x04", "read 0x04"]);
    }

    #[test]
    fn a_scan_keeps_only_the_chips_it_found() {
        let opener = Opener::default();
        for address in [at(0x04), at(0x3E)] {
            opener.answers(address, &[Answer::Value(0), Answer::Value(0)]);
        }
        let mut bus = Bus::new(Box::new(kept(&opener)));
        assert_eq!(bus.scan(), Ok(vec![at(0x04), at(0x3E)]));
        let log = opener.log();
        let opened = log.iter().filter(|line| line.starts_with("open")).count();
        let closed = log.iter().filter(|line| line.starts_with("close")).count();
        assert_eq!(opened - closed, 2, "{log:?}");
        // The two it found answer again without being opened again.
        assert_eq!(bus.scan(), Ok(vec![at(0x04), at(0x3E)]));
        let again = opener.log();
        assert!(!again.contains(&"open 0x04".to_owned()), "{again:?}");
        assert!(!again.contains(&"open 0x3e".to_owned()), "{again:?}");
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
    fn the_systems_error_number_says_what_a_failed_ask_means() {
        for code in [libc::EIO, libc::EREMOTEIO, libc::ENXIO] {
            assert_eq!(Answer::from_os(Some(code), "no".into()), Answer::Nobody);
        }
        assert_eq!(
            Answer::from_os(Some(libc::ETIMEDOUT), "slow".into()),
            Answer::TimedOut
        );
        assert_eq!(
            Answer::from_os(Some(libc::EBUSY), "Device or resource busy".into()),
            Answer::Fault("Device or resource busy".into())
        );
        assert_eq!(
            Answer::from_os(None, "something else".into()),
            Answer::Fault("something else".into())
        );
    }

    #[test]
    fn a_write_nobody_takes_is_not_logged_but_a_fault_is_once() {
        let nobody = Answer::from_os(Some(libc::EREMOTEIO), "Remote I/O error".into());
        let mut quiet = bus(&[], nobody);
        let (written, notes) = logged(|| quiet.write(at(0x62), &[0x00, 0x00]));
        assert_eq!(written, Ok(Answer::Nobody));
        assert_eq!(notes, "");

        let fault = Answer::from_os(Some(libc::EBUSY), "Device or resource busy".into());
        let mut failing = bus(&[], fault.clone());
        let (written, notes) = logged(|| {
            let first = failing.write(at(0x62), &[0x00, 0x00]);
            let second = failing.write(at(0x62), &[0x00, 0x00]);
            (first, second)
        });
        assert_eq!(written, (Ok(fault.clone()), Ok(fault)));
        assert_eq!(notes.lines().count(), 1, "{notes}");
        assert!(notes.contains("the I2C bus failed"), "{notes}");
        assert!(notes.contains("Device or resource busy"), "{notes}");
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
